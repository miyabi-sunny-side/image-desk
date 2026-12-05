//! 3D poses: CRUD storage, filename-based control map classification, safe ZIP import, and
//! schema validation for `PoseDocument` JSON.
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Cursor, Read as _};
use std::path::Path;

use crate::store::Refused;

/// Maximum length of a pose name, in characters.
pub const NAME_MAX: usize = 200;
/// Maximum total uncompressed size of an imported ZIP archive (64 MiB).
pub const ZIP_UNCOMPRESSED_MAX: u64 = 64 << 20;
/// Maximum number of files inspected in an imported ZIP archive.
pub const ZIP_ENTRIES_MAX: usize = 32;

/// A saved 3D pose (or externally imported pose map set).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub id: i64,
    pub name: String,
    pub reading: String,
    pub pose_json: Option<Value>,
    pub tags: String,
    pub openpose_image: Option<i64>,
    pub depth_image: Option<i64>,
    pub normal_image: Option<i64>,
    pub preview_image: Option<i64>,
    pub created: i64,
    pub updated: i64,
}

/// An asynchronous SAM 3D Body pose extraction job record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoseExtraction {
    pub id: i64,
    pub source_picture: i64,
    pub name: String,
    pub state: String,
    pub pose_id: Option<i64>,
    pub error: Option<String>,
    pub created: i64,
    pub updated: i64,
}

/// Standard 19 humanoid bone names used by `PoseDocument`.
pub const STANDARD_BONES: [&str; 19] = [
    "hips",
    "spine",
    "chest",
    "neck",
    "head",
    "leftShoulder",
    "leftUpperArm",
    "leftLowerArm",
    "leftHand",
    "rightShoulder",
    "rightUpperArm",
    "rightLowerArm",
    "rightHand",
    "leftUpperLeg",
    "leftLowerLeg",
    "leftFoot",
    "rightUpperLeg",
    "rightLowerLeg",
    "rightFoot",
];

fn normalize_quat(q: [f64; 4]) -> [f64; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if !len.is_finite() || len < 1e-12 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    }
}

/// Converts a Rodrigues axis-angle 3-vector (radians) to a unit quaternion `[x, y, z, w]`.
fn axis_angle_to_quat(aa: [f64; 3]) -> [f64; 4] {
    let angle = (aa[0] * aa[0] + aa[1] * aa[1] + aa[2] * aa[2]).sqrt();
    if !angle.is_finite() || angle < 1e-12 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let half = angle * 0.5;
    let s = half.sin() / angle;
    normalize_quat([aa[0] * s, aa[1] * s, aa[2] * s, half.cos()])
}

/// Converts a 3x3 column-or-row-major rotation matrix `m[row][col]` to a unit quaternion
/// `[x, y, z, w]`.
fn rotmat_to_quat(m: [[f64; 3]; 3]) -> [f64; 4] {
    let trace = m[0][0] + m[1][1] + m[2][2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
            0.25 * s,
        ]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        [
            0.25 * s,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[2][1] - m[1][2]) / s,
        ]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        [
            (m[0][1] + m[1][0]) / s,
            0.25 * s,
            (m[1][2] + m[2][1]) / s,
            (m[0][2] - m[2][0]) / s,
        ]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        [
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            0.25 * s,
            (m[1][0] - m[0][1]) / s,
        ]
    };
    normalize_quat(q)
}

fn vec3_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec3_mid(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        0.5 * (a[0] + b[0]),
        0.5 * (a[1] + b[1]),
        0.5 * (a[2] + b[2]),
    ]
}

fn vec3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn vec3_normalize(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = vec3_dot(v, v).sqrt();
    if !len.is_finite() || len < 1e-8 {
        None
    } else {
        Some([v[0] / len, v[1] / len, v[2] / len])
    }
}

fn quat_conj(q: [f64; 4]) -> [f64; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    normalize_quat([
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ])
}

fn quat_rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let qv = [q[0], q[1], q[2]];
    let t = vec3_cross(qv, v);
    let t2 = [2.0 * t[0], 2.0 * t[1], 2.0 * t[2]];
    let c = vec3_cross(qv, t2);
    [
        v[0] + q[3] * t2[0] + c[0],
        v[1] + q[3] * t2[1] + c[1],
        v[2] + q[3] * t2[2] + c[2],
    ]
}

/// Shortest-arc unit quaternion rotating unit vector `from` onto unit vector `to`.
fn quat_from_to(from: [f64; 3], to: [f64; 3]) -> [f64; 4] {
    let dot = vec3_dot(from, to).clamp(-1.0, 1.0);
    if dot > 0.999_999 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    if dot < -0.999_999 {
        let ortho = if from[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let axis = vec3_normalize(vec3_cross(from, ortho)).unwrap_or([0.0, 0.0, 1.0]);
        return [axis[0], axis[1], axis[2], 0.0];
    }
    let c = vec3_cross(from, to);
    normalize_quat([c[0], c[1], c[2], 1.0 + dot])
}

fn parse_vec3(v: &Value) -> Option<[f64; 3]> {
    let arr = v.as_array()?;
    if arr.len() != 3 {
        return None;
    }
    let out = [arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?];
    out.iter().all(|n| n.is_finite()).then_some(out)
}

fn parse_rotation(v: &Value) -> Option<[f64; 4]> {
    let arr = v.as_array()?;
    match arr.len() {
        4 => {
            let q = [
                arr[0].as_f64()?,
                arr[1].as_f64()?,
                arr[2].as_f64()?,
                arr[3].as_f64()?,
            ];
            q.iter().all(|n| n.is_finite()).then(|| normalize_quat(q))
        }
        3 => {
            if let (Some(r0), Some(r1), Some(r2)) = (
                parse_vec3(&arr[0]),
                parse_vec3(&arr[1]),
                parse_vec3(&arr[2]),
            ) {
                return Some(rotmat_to_quat([r0, r1, r2]));
            }
            let aa = [arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?];
            aa.iter()
                .all(|n| n.is_finite())
                .then(|| axis_angle_to_quat(aa))
        }
        9 => {
            let mut vals = [0.0; 9];
            for (dst, src) in vals.iter_mut().zip(arr) {
                let n = src.as_f64()?;
                if !n.is_finite() {
                    return None;
                }
                *dst = n;
            }
            Some(rotmat_to_quat([
                [vals[0], vals[1], vals[2]],
                [vals[3], vals[4], vals[5]],
                [vals[6], vals[7], vals[8]],
            ]))
        }
        _ => None,
    }
}

/// COCO-18 `OpenPose` names matching ComfyUI `v0.47.1` `glb_shared.py::OPENPOSE_18_NAMES`.
const OPENPOSE_18_NAMES: [&str; 18] = [
    "Nose",
    "Neck",
    "RShoulder",
    "RElbow",
    "RWrist",
    "LShoulder",
    "LElbow",
    "LWrist",
    "RHip",
    "RKnee",
    "RAnkle",
    "LHip",
    "LKnee",
    "LAnkle",
    "REye",
    "LEye",
    "REar",
    "LEar",
];

/// Mapping from OpenPose-18 keypoint index to MHR-70 joint index, matching ComfyUI `v0.47.1`
/// `comfy_extras/sam3d_body/export/glb_shared.py::OPENPOSE18_TO_MHR70`.
const OPENPOSE18_TO_MHR70: [usize; 18] = [
    0,  // 0  Nose
    69, // 1  Neck
    6,  // 2  RShoulder
    8,  // 3  RElbow
    41, // 4  RWrist
    5,  // 5  LShoulder
    7,  // 6  LElbow
    62, // 7  LWrist
    10, // 8  RHip
    12, // 9  RKnee
    14, // 10 RAnkle
    9,  // 11 LHip
    11, // 12 LKnee
    13, // 13 LAnkle
    2,  // 14 REye
    1,  // 15 LEye
    4,  // 16 REar
    3,  // 17 LEar
];

/// Converts `OpenCV` camera-space (`+Y` down, `+Z` forward) coordinates to right-handed Y-up glTF
/// coordinates (`glb_shared.py::unflip`).
fn unflip_cv_to_yup(p: [f64; 3]) -> [f64; 3] {
    [p[0], -p[1], -p[2]]
}

type SolvedPose = ([f64; 3], [f64; 4], serde_json::Map<String, Value>);

/// Computes the body root quaternion matching the Three.js mannequin frame (`+X` left, `+Y` up,
/// `+Z` front) from hip/shoulder/neck keypoints.
fn root_rotation_from_openpose18(
    neck: Option<[f64; 3]>,
    mid_hip: Option<[f64; 3]>,
    l_hip: Option<[f64; 3]>,
    r_hip: Option<[f64; 3]>,
    l_shoulder: Option<[f64; 3]>,
    r_shoulder: Option<[f64; 3]>,
) -> [f64; 4] {
    let up_hint = neck
        .zip(mid_hip)
        .and_then(|(n, h)| vec3_normalize(vec3_sub(n, h)))
        .unwrap_or([0.0, 1.0, 0.0]);
    let left_hint = l_hip
        .zip(r_hip)
        .and_then(|(l, r)| vec3_normalize(vec3_sub(l, r)))
        .or_else(|| {
            l_shoulder
                .zip(r_shoulder)
                .and_then(|(l, r)| vec3_normalize(vec3_sub(l, r)))
        })
        .unwrap_or([1.0, 0.0, 0.0]);
    if let Some(z_axis) = vec3_normalize(vec3_cross(left_hint, up_hint)) {
        let x_axis = vec3_normalize(vec3_cross(up_hint, z_axis)).unwrap_or(left_hint);
        rotmat_to_quat([
            [x_axis[0], up_hint[0], z_axis[0]],
            [x_axis[1], up_hint[1], z_axis[1]],
            [x_axis[2], up_hint[2], z_axis[2]],
        ])
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// Solves hierarchical mannequin bone rotations (matching `client/src/lib/pose/skeleton.ts`
/// `RIG_SPECS`) from Y-up 3D OpenPose-18 keypoint positions.
fn solve_bones_from_openpose18(kp: &[Option<[f64; 3]>; 18]) -> Result<SolvedPose, String> {
    const ID: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
    let present = kp.iter().filter(|p| p.is_some()).count();
    if present < 4 {
        return Err(format!(
            "sam3d skeleton: need at least 4 valid 3D keypoints, got {present}"
        ));
    }

    let neck = kp[1].or_else(|| Some(vec3_mid(kp[5]?, kp[2]?)));
    let mid_hip = match (kp[11], kp[8]) {
        (Some(l), Some(r)) => Some(vec3_mid(l, r)),
        (l, r) => l.or(r),
    };
    let root_rot = root_rotation_from_openpose18(neck, mid_hip, kp[11], kp[8], kp[5], kp[2]);

    let mut world = std::collections::HashMap::<&str, [f64; 4]>::new();
    let mut local = serde_json::Map::new();
    for name in STANDARD_BONES {
        local.insert(name.to_owned(), serde_json::json!(ID));
    }
    world.insert("hips", root_rot);

    let mut solve = |bone: &'static str,
                     parent: &'static str,
                     rest_dir: [f64; 3],
                     a: Option<[f64; 3]>,
                     b: Option<[f64; 3]>| {
        let parent_w = *world.get(parent).unwrap_or(&root_rot);
        let q_local = if let (Some(pa), Some(pb)) = (a, b)
            && let Some(dir_w) = vec3_normalize(vec3_sub(pb, pa))
            && let Some(unit_local) = vec3_normalize(quat_rotate(quat_conj(parent_w), dir_w))
        {
            quat_from_to(rest_dir, unit_local)
        } else {
            ID
        };
        local.insert(bone.to_owned(), serde_json::json!(q_local));
        world.insert(bone, quat_mul(parent_w, q_local));
    };

    let shoulder_mid = kp[5].zip(kp[2]).map(|(l, r)| vec3_mid(l, r));
    let ear_mid = kp[16].zip(kp[17]).map(|(r, l)| vec3_mid(r, l));
    solve("spine", "hips", [0.0, 1.0, 0.0], mid_hip, neck);
    solve(
        "chest",
        "spine",
        [0.0, 1.0, 0.0],
        mid_hip,
        shoulder_mid.or(neck),
    );
    solve("neck", "chest", [0.0, 1.0, 0.0], neck, kp[0]);
    solve("head", "neck", [0.0, 0.0, 1.0], ear_mid, kp[0]);

    solve("leftShoulder", "chest", [1.0, 0.0, 0.0], neck, kp[5]);
    solve(
        "leftUpperArm",
        "leftShoulder",
        [1.0, 0.0, 0.0],
        kp[5],
        kp[6],
    );
    solve(
        "leftLowerArm",
        "leftUpperArm",
        [1.0, 0.0, 0.0],
        kp[6],
        kp[7],
    );

    solve("rightShoulder", "chest", [-1.0, 0.0, 0.0], neck, kp[2]);
    solve(
        "rightUpperArm",
        "rightShoulder",
        [-1.0, 0.0, 0.0],
        kp[2],
        kp[3],
    );
    solve(
        "rightLowerArm",
        "rightUpperArm",
        [-1.0, 0.0, 0.0],
        kp[3],
        kp[4],
    );

    solve("leftUpperLeg", "hips", [0.0, -1.0, 0.0], kp[11], kp[12]);
    solve(
        "leftLowerLeg",
        "leftUpperLeg",
        [0.0, -1.0, 0.0],
        kp[12],
        kp[13],
    );
    solve("rightUpperLeg", "hips", [0.0, -1.0, 0.0], kp[8], kp[9]);
    solve(
        "rightLowerLeg",
        "rightUpperLeg",
        [0.0, -1.0, 0.0],
        kp[9],
        kp[10],
    );

    Ok(([0.0, 0.0, 0.0], root_rot, local))
}

/// Parses a ComfyUI `v0.47.1` `BuildPoseFile(format="glb", mesh_style="openpose")` GLB binary
/// into a validated `PoseDocument` (version 1) by extracting the 18 `openpose_<Name>` 3D keypoint
/// node translations from the glTF JSON chunk and solving hierarchical bone rotations.
///
/// # Errors
///
/// Returns an error when `glb` is not a valid GLB 2.0 binary or contains fewer than 4 `OpenPose`
/// keypoint nodes.
pub fn openpose_glb_to_pose_doc(glb: &[u8]) -> Result<Value, String> {
    if glb.len() < 20 || &glb[0..4] != b"glTF" {
        return Err("sam3d glb: not a valid GLB binary".into());
    }
    let chunk_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    let chunk_type = u32::from_le_bytes([glb[16], glb[17], glb[18], glb[19]]);
    if chunk_type != 0x4E4F_534A || 20 + chunk_len > glb.len() {
        return Err("sam3d glb: missing or truncated JSON chunk".into());
    }
    let gltf: Value = serde_json::from_slice(&glb[20..20 + chunk_len])
        .map_err(|e| format!("sam3d glb: invalid JSON chunk: {e}"))?;
    let nodes = gltf
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| "sam3d glb: missing nodes array".to_owned())?;

    // Compute world translation for each node (OpenPose joint nodes are siblings under the track
    // root with plain translations).
    let mut parent_of = vec![None::<usize>; nodes.len()];
    for (idx, node) in nodes.iter().enumerate() {
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            for child in children {
                if let Some(ci) = child.as_u64().and_then(|u| usize::try_from(u).ok())
                    && ci < nodes.len()
                {
                    parent_of[ci] = Some(idx);
                }
            }
        }
    }
    let world_pos = |mut idx: usize| -> Option<[f64; 3]> {
        let mut total = [0.0, 0.0, 0.0];
        let mut has_translation = false;
        let mut depth = 0;
        while depth < 32 {
            if let Some(t) = nodes[idx].get("translation").and_then(parse_vec3) {
                total[0] += t[0];
                total[1] += t[1];
                total[2] += t[2];
                has_translation = true;
            }
            if let Some(p) = parent_of[idx] {
                idx = p;
                depth += 1;
            } else {
                break;
            }
        }
        has_translation.then_some(total)
    };

    let mut kp: [Option<[f64; 3]>; 18] = [None; 18];
    for (idx, node) in nodes.iter().enumerate() {
        let Some(name) = node.get("name").and_then(Value::as_str) else {
            continue;
        };
        let suffix = name
            .strip_prefix("openpose_")
            .or_else(|| name.rsplit_once("_openpose_").map(|(_, s)| s));
        if let Some(kp_name) = suffix
            && let Some(slot) = OPENPOSE_18_NAMES.iter().position(|&n| n == kp_name)
            && kp[slot].is_none()
        {
            kp[slot] = world_pos(idx);
        }
    }

    let (root_pos, root_rot, bones) = solve_bones_from_openpose18(&kp)?;
    let doc = serde_json::json!({
        "version": 1,
        "camera": {
            "position": [0.0, 1.15, 2.8],
            "target": [0.0, 0.95, 0.0],
            "fov": 40.0,
        },
        "actors": [{
            "id": "actor-1",
            "rig": "mannequin",
            "root": {
                "position": root_pos,
                "rotation": root_rot,
            },
            "bones": Value::Object(bones),
        }],
    });
    validate_pose_json(&doc)?;
    Ok(doc)
}

/// Strips common rig namespace prefixes (Mixamo, Biped, `UniVRM` `J_Bip`, Blender/`UniRig`) from a
/// lowercased bone name, keeping canonical alignment with `client/src/lib/pose/boneMap.ts`.
fn strip_bone_prefix(raw: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    if let Some(rest) = s.strip_prefix("mixamorig") {
        let rest = rest.trim_start_matches(|c: char| c == ':' || c == '_' || c.is_ascii_digit());
        s = rest.to_owned();
    } else if let Some(rest) = s.strip_prefix("bip") {
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        if digits.len() < rest.len() {
            s = digits.trim_start_matches([':', '_', ' ', '-']).to_owned();
        }
    }
    if let Some(rest) = s.strip_prefix("j_bip_c_") {
        s = rest.to_owned();
    } else if let Some(rest) = s.strip_prefix("j_bip_l_") {
        s = format!("left_{rest}");
    } else if let Some(rest) = s.strip_prefix("j_bip_r_") {
        s = format!("right_{rest}");
    }
    for prefix in ["def", "org", "mch", "bone", "joint", "unirig"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            let trimmed = rest.trim_start_matches([':', '_', '.', '-']);
            if trimmed.len() < rest.len() {
                s = trimmed.to_owned();
                break;
            }
        }
    }
    s
}

/// Normalizes a raw bone name (Mixamo, `UniRig`, VRM Humanoid, `UniVRM` `J_Bip`, SMPL, Blender,
/// or BVH) into one of the 19 canonical [`STANDARD_BONES`] names.
///
/// Kept in strict lockstep with `client/src/lib/pose/boneMap.ts`.
#[must_use]
pub fn map_bone_name(raw: &str) -> Option<&'static str> {
    let stripped = strip_bone_prefix(raw);
    if stripped.is_empty() {
        return None;
    }
    let compact: String = stripped
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    match compact.as_str() {
        "hips" | "pelvis" | "root" => Some("hips"),
        "spine" | "spine1" | "torso" => Some("spine"),
        "chest" | "chest1" | "spine2" | "spine3" | "upperchest" => Some("chest"),
        "neck" => Some("neck"),
        "head" => Some("head"),
        "leftshoulder" | "leftcollar" | "lcollar" | "lclavicle" | "claviclel" | "shoulderl"
        | "collarl" => Some("leftShoulder"),
        "leftupperarm" | "upperarml" | "lupperarm" | "leftarm" | "larm" | "arml" | "lshoulder" => {
            Some("leftUpperArm")
        }
        "leftlowerarm" | "lowerarml" | "llowerarm" | "leftforearm" | "forearml" | "lforearm"
        | "leftelbow" | "lelbow" | "elbowl" => Some("leftLowerArm"),
        "lefthand" | "handl" | "lhand" | "leftwrist" | "lwrist" | "wristl" => Some("leftHand"),
        "rightshoulder" | "rightcollar" | "rcollar" | "rclavicle" | "clavicler" | "shoulderr"
        | "collarr" => Some("rightShoulder"),
        "rightupperarm" | "upperarmr" | "rupperarm" | "rightarm" | "rarm" | "armr"
        | "rshoulder" => Some("rightUpperArm"),
        "rightlowerarm" | "lowerarmr" | "rlowerarm" | "rightforearm" | "forearmr" | "rforearm"
        | "rightelbow" | "relbow" | "elbowr" => Some("rightLowerArm"),
        "righthand" | "handr" | "rhand" | "rightwrist" | "rwrist" | "wristr" => Some("rightHand"),
        "leftupperleg" | "upperlegl" | "lupperleg" | "leftupleg" | "uplegl" | "lupleg"
        | "leftthigh" | "thighl" | "lthigh" | "lefthip" | "lhip" | "hipl" => Some("leftUpperLeg"),
        "leftlowerleg" | "lowerlegl" | "llowerleg" | "leftleg" | "legl" | "lleg" | "leftshin"
        | "shinl" | "lshin" | "leftcalf" | "calfl" | "lcalf" | "leftknee" | "lknee" | "kneel" => {
            Some("leftLowerLeg")
        }
        "leftfoot" | "footl" | "lfoot" | "leftankle" | "lankle" | "anklel" => Some("leftFoot"),
        "rightupperleg" | "upperlegr" | "rupperleg" | "rightupleg" | "uplegr" | "rupleg"
        | "rightthigh" | "thighr" | "rthigh" | "righthip" | "rhip" | "hipr" => {
            Some("rightUpperLeg")
        }
        "rightlowerleg" | "lowerlegr" | "rlowerleg" | "rightleg" | "legr" | "rleg"
        | "rightshin" | "shinr" | "rshin" | "rightcalf" | "calfr" | "rcalf" | "rightknee"
        | "rknee" | "kneer" => Some("rightLowerLeg"),
        "rightfoot" | "footr" | "rfoot" | "rightankle" | "rankle" | "ankler" => Some("rightFoot"),
        _ => None,
    }
}

/// Extracts an OpenPose-18 array (in Y-up coordinates) from a raw JSON keypoint list (either
/// MHR-70 with >= 70 points or OpenPose-18 with 18 points). Applies OpenCV->glTF Y/Z unflip when
/// the input is in `OpenCV` Y-down camera coordinates (`neck.y < mid_hip.y` and not tagged `y_up`).
fn openpose18_from_points_array(arr: &[Value], force_yup: bool) -> Option<[Option<[f64; 3]>; 18]> {
    let points: Vec<Option<[f64; 3]>> = arr.iter().map(parse_vec3).collect();
    let mut kp: [Option<[f64; 3]>; 18] = [None; 18];
    if points.len() >= 70 {
        for (slot, &mhr_idx) in OPENPOSE18_TO_MHR70.iter().enumerate() {
            kp[slot] = points[mhr_idx];
        }
    } else if points.len() == 18 {
        for (slot, pt) in points.into_iter().enumerate() {
            kp[slot] = pt;
        }
    } else {
        return None;
    }
    let valid = kp.iter().filter(|p| p.is_some()).count();
    if valid < 4 {
        return None;
    }
    if !force_yup {
        let neck = kp[1].or_else(|| Some(vec3_mid(kp[5]?, kp[2]?)));
        let mid_hip = kp[11].zip(kp[8]).map(|(l, r)| vec3_mid(l, r));
        if let (Some(n), Some(h)) = (neck, mid_hip)
            && n[1] < h[1]
        {
            for slot in &mut kp {
                if let Some(p) = *slot {
                    *slot = Some(unflip_cv_to_yup(p));
                }
            }
        }
    }
    Some(kp)
}

fn apply_joints_field(
    joints: &Value,
    force_yup: bool,
    already_solved: bool,
    bones: &mut serde_json::Map<String, Value>,
    solved_root: &mut Option<([f64; 3], [f64; 4])>,
) -> bool {
    if let Some(map) = joints.as_object() {
        let mut matched_rot = false;
        let mut named_kp: [Option<[f64; 3]>; 18] = [None; 18];
        for (k, v) in map {
            if let Some(rot) = v.get("rotation").and_then(parse_rotation)
                && let Some(std_name) = map_bone_name(k)
            {
                bones.insert(std_name.to_owned(), serde_json::json!(rot));
                matched_rot = true;
            }
            if let Some(pos) = v
                .get("position")
                .and_then(parse_vec3)
                .or_else(|| parse_vec3(v))
                && let Some(slot) = OPENPOSE_18_NAMES
                    .iter()
                    .position(|&n| n.eq_ignore_ascii_case(k.trim_start_matches("openpose_")))
            {
                named_kp[slot] = Some(pos);
            }
        }
        if matched_rot {
            return true;
        }
        if !already_solved
            && let Ok((rp, rr, solved_bones)) = solve_bones_from_openpose18(&named_kp)
        {
            *solved_root = Some((rp, rr));
            *bones = solved_bones;
            return true;
        }
    } else if let Some(arr) = joints.as_array() {
        if !already_solved
            && let Some(kp) = openpose18_from_points_array(arr, force_yup)
            && let Ok((rp, rr, solved_bones)) = solve_bones_from_openpose18(&kp)
        {
            *solved_root = Some((rp, rr));
            *bones = solved_bones;
            return true;
        }
        let mut matched = false;
        for entry in arr {
            if let Some(name) = entry.get("name").and_then(Value::as_str)
                && let Some(std_name) = map_bone_name(name)
                && let Some(rot) = entry.get("rotation").and_then(parse_rotation)
            {
                bones.insert(std_name.to_owned(), serde_json::json!(rot));
                matched = true;
            }
        }
        return matched;
    }
    false
}

/// Converts a SAM 3D Body skeleton JSON payload into a validated `PoseDocument` (version 1).
///
/// Accepts:
/// - Real SAM 3D Body / MHR-70 3D keypoint arrays under `joint_positions`, `pred_keypoints_3d`,
///   `pred_joint_coords`, `keypoints_3d`, or `joints` (70 MHR-70 or 18 OpenPose-18 `[x, y, z]`
///   vectors) -> solves hierarchical 3D bone rotations.
/// - Named bone rotations under `bones`, `rotations`, `body_pose`, `joint_rotations`, or `joints`
///   map (as `[x, y, z, w]` quaternions, `[rx, ry, rz]` Rodrigues axis-angle, or 3x3 rotation
///   matrices).
/// - Optional `root` / `global_orient` / `global_rot` / `transl` and `camera` / `focal_length`.
///
/// Rejects payloads that contain no usable 3D keypoints or bone rotations (never falls back to a
/// placeholder T-pose).
///
/// # Errors
///
/// Returns an error when `raw` is not an object or contains no recognizable, usable pose data.
pub fn sam3d_to_pose_doc(raw: &Value) -> Result<Value, String> {
    let Some(obj) = raw.as_object() else {
        return Err("sam3d skeleton: expected a JSON object".into());
    };
    let mut bones = serde_json::Map::new();
    for name in STANDARD_BONES {
        bones.insert(name.to_owned(), serde_json::json!([0.0, 0.0, 0.0, 1.0]));
    }
    let force_yup = obj
        .get("coordinate_system")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("y_up") || s.eq_ignore_ascii_case("gltf"));

    let mut solved_root: Option<([f64; 3], [f64; 4])> = None;
    let mut recognized = false;

    for field in [
        "joint_positions",
        "pred_keypoints_3d",
        "pred_joint_coords",
        "keypoints_3d",
    ] {
        if let Some(arr) = obj.get(field).and_then(Value::as_array)
            && let Some(kp) = openpose18_from_points_array(arr, force_yup)
            && let Ok((rp, rr, solved_bones)) = solve_bones_from_openpose18(&kp)
        {
            solved_root = Some((rp, rr));
            bones = solved_bones;
            recognized = true;
            break;
        }
    }
    for field in ["bones", "rotations", "body_pose", "joint_rotations"] {
        if let Some(map) = obj.get(field).and_then(Value::as_object) {
            for (k, v) in map {
                if let (Some(std_name), Some(q)) = (map_bone_name(k), parse_rotation(v)) {
                    bones.insert(std_name.to_owned(), serde_json::json!(q));
                    recognized = true;
                }
            }
        }
    }
    if let Some(joints) = obj.get("joints")
        && apply_joints_field(joints, force_yup, recognized, &mut bones, &mut solved_root)
    {
        recognized = true;
    }

    let root_pos = obj
        .get("root")
        .and_then(|r| r.get("position"))
        .and_then(parse_vec3)
        .or_else(|| obj.get("transl").and_then(parse_vec3))
        .or_else(|| solved_root.map(|(p, _)| p))
        .unwrap_or([0.0, 0.0, 0.0]);
    let root_rot = obj
        .get("root")
        .and_then(|r| r.get("rotation"))
        .and_then(parse_rotation)
        .or_else(|| obj.get("global_orient").and_then(parse_rotation))
        .or_else(|| obj.get("global_rot").and_then(parse_rotation))
        .or_else(|| solved_root.map(|(_, r)| r))
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    if obj.get("global_orient").and_then(parse_rotation).is_some()
        || obj.get("global_rot").and_then(parse_rotation).is_some()
        || obj.get("transl").and_then(parse_vec3).is_some()
    {
        recognized = true;
    }
    if !recognized {
        return Err("sam3d skeleton: missing usable 3D keypoints or bone rotations".into());
    }

    let cam_obj = obj.get("camera").and_then(Value::as_object);
    let cam_pos = cam_obj
        .and_then(|c| c.get("position"))
        .and_then(parse_vec3)
        .unwrap_or([0.0, 1.15, 2.8]);
    let cam_target = cam_obj
        .and_then(|c| c.get("target"))
        .and_then(parse_vec3)
        .unwrap_or([0.0, 0.95, 0.0]);
    let cam_fov = cam_obj
        .and_then(|c| c.get("fov"))
        .and_then(Value::as_f64)
        .filter(|fov| fov.is_finite() && (5.0..=150.0).contains(fov))
        .unwrap_or(40.0);

    let doc = serde_json::json!({
        "version": 1,
        "camera": { "position": cam_pos, "target": cam_target, "fov": cam_fov },
        "actors": [{
            "id": "actor-1",
            "rig": "mannequin",
            "root": { "position": root_pos, "rotation": root_rot },
            "bones": Value::Object(bones),
        }],
    });
    validate_pose_json(&doc)?;
    Ok(doc)
}

/// Payload for creating a pose (`POST /api/poses`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePose {
    pub name: String,
    #[serde(default)]
    pub reading: String,
    #[serde(default)]
    pub pose_json: Option<Value>,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub openpose_image: Option<i64>,
    #[serde(default)]
    pub depth_image: Option<i64>,
    #[serde(default)]
    pub normal_image: Option<i64>,
    #[serde(default)]
    pub preview_image: Option<i64>,
}

/// Payload for updating a pose (`PATCH /api/poses/{id}`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePose {
    pub name: Option<String>,
    pub reading: Option<String>,
    pub pose_json: Option<Option<Value>>,
    pub tags: Option<String>,
    pub openpose_image: Option<Option<i64>>,
    pub depth_image: Option<Option<i64>>,
    pub normal_image: Option<Option<i64>>,
    pub preview_image: Option<Option<i64>>,
}

/// Which control map slot an imported filename maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapSlot {
    Openpose,
    Depth,
    Normal,
    Preview,
}

/// Classifies an imported filename into `Openpose`, `Depth`, `Normal`, or `Preview`.
#[must_use]
pub fn classify_filename(filename: &str) -> MapSlot {
    let base = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .to_ascii_lowercase();
    if base.contains("openpose") || base.contains("pose") {
        MapSlot::Openpose
    } else if base.contains("depth") {
        MapSlot::Depth
    } else if base.contains("normal") {
        MapSlot::Normal
    } else {
        MapSlot::Preview
    }
}

/// Folds a pose name for case-insensitive uniqueness checks.
#[must_use]
pub fn fold_name(name: &str) -> String {
    name.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Validates a pose JSON document (`version: 1`, `camera`, `actors`).
///
/// # Errors
///
/// Explains which required field is missing or invalid.
pub fn validate_pose_json(doc: &Value) -> Result<(), String> {
    let Some(obj) = doc.as_object() else {
        return Err("pose_json: must be a JSON object".into());
    };
    if obj.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("pose_json.version: must be 1".into());
    }
    let Some(camera) = obj.get("camera").and_then(Value::as_object) else {
        return Err("pose_json.camera: must be an object".into());
    };
    for key in ["position", "target"] {
        let valid = camera
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|arr| arr.len() == 3 && arr.iter().all(Value::is_number));
        if !valid {
            return Err(format!("pose_json.camera.{key}: must be [x, y, z]"));
        }
    }
    if !camera
        .get("fov")
        .and_then(Value::as_f64)
        .is_some_and(|fov| fov.is_finite() && (5.0..=150.0).contains(&fov))
    {
        return Err("pose_json.camera.fov: must be a number between 5 and 150".into());
    }
    let Some(actors) = obj.get("actors").and_then(Value::as_array) else {
        return Err("pose_json.actors: must be an array".into());
    };
    if actors.is_empty() {
        return Err("pose_json.actors: must contain at least one actor".into());
    }
    Ok(())
}

/// Extracts and validates images from a ZIP archive, rejecting path traversal, excessive size,
/// and non-image entries.
///
/// # Errors
///
/// Explains why the ZIP archive or an entry was rejected.
pub fn extract_zip_images(
    bytes: &[u8],
) -> Result<Vec<(String, crate::picture::Normalized)>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("zip: invalid archive: {error}"))?;
    if archive.len() > ZIP_ENTRIES_MAX {
        return Err(format!(
            "zip: too many entries ({}, at most {ZIP_ENTRIES_MAX})",
            archive.len()
        ));
    }
    let mut total: u64 = 0;
    let mut out = Vec::new();
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|error| format!("zip: entry {idx} unreadable: {error}"))?;
        let raw_name = entry
            .name()
            .map_err(|error| format!("zip: entry {idx} name invalid: {error}"))?
            .into_owned();
        if raw_name.contains('\\') || raw_name.starts_with('/') || entry.enclosed_name().is_none() {
            return Err(format!("zip: unsafe entry path `{raw_name}`"));
        }
        if entry.is_dir() || raw_name.starts_with("__MACOSX/") {
            continue;
        }
        let base = Path::new(&raw_name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if base.starts_with('.') {
            continue;
        }
        let mut buf = Vec::new();
        let limit = ZIP_UNCOMPRESSED_MAX.saturating_sub(total).saturating_add(1);
        entry
            .by_ref()
            .take(limit)
            .read_to_end(&mut buf)
            .map_err(|error| format!("zip: `{raw_name}` read failed: {error}"))?;
        total = total.saturating_add(u64::try_from(buf.len()).unwrap_or(u64::MAX));
        if total > ZIP_UNCOMPRESSED_MAX {
            return Err("zip: uncompressed size exceeds 64 MiB limit".into());
        }
        let normalized = crate::picture::normalized(&buf)
            .map_err(|error| format!("zip: `{raw_name}` is not a valid image: {error}"))?;
        out.push((raw_name, normalized));
    }
    if out.is_empty() {
        return Err("zip: archive contains no images".into());
    }
    Ok(out)
}

fn read_pose(row: &Row) -> rusqlite::Result<Pose> {
    let pose_json: Option<String> = row.get("pose_json")?;
    let pose_json = pose_json
        .map(|text| {
            serde_json::from_str::<Value>(&text).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .transpose()?;
    Ok(Pose {
        id: row.get("id")?,
        name: row.get("name")?,
        reading: row.get("reading")?,
        pose_json,
        tags: row.get("tags")?,
        openpose_image: row.get("openpose_image")?,
        depth_image: row.get("depth_image")?,
        normal_image: row.get("normal_image")?,
        preview_image: row.get("preview_image")?,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

fn check_control_images(conn: &Connection, images: [Option<i64>; 4]) -> Result<(), Refused> {
    for id in images.into_iter().flatten() {
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM control_images WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(Refused::NotFound(format!("there is no control image {id}")));
        }
    }
    Ok(())
}

/// Lists poses matching `query` (words matched against name, reading, or tags), newest first.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn list(conn: &Connection, query: &str) -> Result<Vec<Pose>, Refused> {
    let mut stmt = conn.prepare(
        "SELECT id, name, reading, pose_json, tags, openpose_image, depth_image, normal_image, \
         preview_image, created, updated FROM poses ORDER BY updated DESC, id DESC",
    )?;
    let all: Vec<Pose> = stmt
        .query_map([], read_pose)?
        .collect::<rusqlite::Result<_>>()?;
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Ok(all);
    }
    Ok(all
        .into_iter()
        .filter(|pose| {
            let hay = format!(
                "{} {} {}",
                pose.name.to_lowercase(),
                pose.reading.to_lowercase(),
                pose.tags.to_lowercase()
            );
            words.iter().all(|w| hay.contains(w))
        })
        .collect())
}

/// Fetches a pose by `id`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Pose>, Refused> {
    Ok(conn
        .query_row(
            "SELECT id, name, reading, pose_json, tags, openpose_image, depth_image, \
             normal_image, preview_image, created, updated FROM poses WHERE id = ?1",
            [id],
            read_pose,
        )
        .optional()?)
}

/// Creates a new pose.
///
/// # Errors
///
/// [`Refused::Conflict`] on duplicate name, [`Refused::NotFound`] on missing control image, or
/// [`Refused::Failed`] on database error.
pub fn create(conn: &Connection, input: &CreatePose, now: i64) -> Result<Pose, Refused> {
    let name = input.name.trim();
    let folded = fold_name(name);
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM poses WHERE folded = ?1)",
        [&folded],
        |row| row.get(0),
    )?;
    if exists {
        return Err(Refused::Conflict(format!(
            "name: a pose named `{name}` already exists"
        )));
    }
    check_control_images(
        conn,
        [
            input.openpose_image,
            input.depth_image,
            input.normal_image,
            input.preview_image,
        ],
    )?;
    let pose_json = input
        .pose_json
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| Refused::Failed(error.to_string()))?;
    conn.execute(
        "INSERT INTO poses (name, folded, reading, pose_json, tags, openpose_image, depth_image, \
         normal_image, preview_image, created, updated) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            name,
            folded,
            input.reading.trim(),
            pose_json,
            input.tags.trim(),
            input.openpose_image,
            input.depth_image,
            input.normal_image,
            input.preview_image,
            now,
        ],
    )?;
    let id = conn.last_insert_rowid();
    get(conn, id)?.ok_or_else(|| Refused::Failed("created pose disappeared".into()))
}

/// Generates a unique pose name based on `base` by appending ` (2)`, ` (3)`, etc. if needed.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn unique_name(conn: &Connection, base: &str) -> Result<String, Refused> {
    let base = base.trim();
    let base = if base.is_empty() {
        "Imported Pose"
    } else {
        base
    };
    let mut candidate = base.to_owned();
    for suffix in 2..1000 {
        let folded = fold_name(&candidate);
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM poses WHERE folded = ?1)",
            [&folded],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(candidate);
        }
        candidate = format!("{base} ({suffix})");
    }
    Ok(candidate)
}

/// Updates pose `id` with `patch`.
///
/// # Errors
///
/// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
pub fn update(conn: &Connection, id: i64, patch: &UpdatePose, now: i64) -> Result<Pose, Refused> {
    let Some(current) = get(conn, id)? else {
        return Err(Refused::NotFound(format!("there is no pose {id}")));
    };
    let name = patch
        .name
        .as_deref()
        .map_or(current.name.as_str(), str::trim);
    let folded = fold_name(name);
    let clash: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM poses WHERE folded = ?1 AND id <> ?2)",
        params![&folded, id],
        |row| row.get(0),
    )?;
    if clash {
        return Err(Refused::Conflict(format!(
            "name: a pose named `{name}` already exists"
        )));
    }
    let reading = patch
        .reading
        .as_deref()
        .map_or(current.reading.as_str(), str::trim);
    let tags = patch
        .tags
        .as_deref()
        .map_or(current.tags.as_str(), str::trim);
    let pose_json = match &patch.pose_json {
        Some(v) => v.clone(),
        None => current.pose_json,
    };
    let openpose_image = patch.openpose_image.unwrap_or(current.openpose_image);
    let depth_image = patch.depth_image.unwrap_or(current.depth_image);
    let normal_image = patch.normal_image.unwrap_or(current.normal_image);
    let preview_image = patch.preview_image.unwrap_or(current.preview_image);
    check_control_images(
        conn,
        [openpose_image, depth_image, normal_image, preview_image],
    )?;
    let pose_json_str = pose_json
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| Refused::Failed(error.to_string()))?;
    conn.execute(
        "UPDATE poses SET name = ?1, folded = ?2, reading = ?3, pose_json = ?4, tags = ?5, \
         openpose_image = ?6, depth_image = ?7, normal_image = ?8, preview_image = ?9, \
         updated = ?10 WHERE id = ?11",
        params![
            name,
            folded,
            reading,
            pose_json_str,
            tags,
            openpose_image,
            depth_image,
            normal_image,
            preview_image,
            now,
            id,
        ],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::Failed("updated pose disappeared".into()))
}

/// Deletes pose `id`.
///
/// # Errors
///
/// [`Refused::NotFound`] when it does not exist, or [`Refused::Failed`].
pub fn delete(conn: &Connection, id: i64) -> Result<(), Refused> {
    let removed = conn.execute("DELETE FROM poses WHERE id = ?1", [id])?;
    if removed == 0 {
        return Err(Refused::NotFound(format!("there is no pose {id}")));
    }
    Ok(())
}

fn read_extraction(row: &Row) -> rusqlite::Result<PoseExtraction> {
    Ok(PoseExtraction {
        id: row.get("id")?,
        source_picture: row.get("source_picture")?,
        name: row.get("name")?,
        state: row.get("state")?,
        pose_id: row.get("pose_id")?,
        error: row.get("error")?,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

/// Queues a new SAM 3D Body pose extraction job.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn create_extraction(
    conn: &Connection,
    source_picture: i64,
    name: &str,
    now: i64,
) -> Result<PoseExtraction, Refused> {
    conn.execute(
        "INSERT INTO pose_extractions (source_picture, name, state, created, updated) \
         VALUES (?1, ?2, 'waiting', ?3, ?3)",
        params![source_picture, name.trim(), now],
    )?;
    let id = conn.last_insert_rowid();
    get_extraction(conn, id)?
        .ok_or_else(|| Refused::Failed("created extraction disappeared".into()))
}

/// Fetches a pose extraction job by `id`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn get_extraction(conn: &Connection, id: i64) -> Result<Option<PoseExtraction>, Refused> {
    Ok(conn
        .query_row(
            "SELECT id, source_picture, name, state, pose_id, error, created, updated \
             FROM pose_extractions WHERE id = ?1",
            [id],
            read_extraction,
        )
        .optional()?)
}

/// Claims the next waiting/running pose extraction job for the worker.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn claim_next_extraction(
    conn: &Connection,
    now: i64,
) -> Result<Option<PoseExtraction>, Refused> {
    let next = conn
        .query_row(
            "SELECT id, source_picture, name, state, pose_id, error, created, updated \
             FROM pose_extractions WHERE state IN ('running', 'waiting') \
             ORDER BY CASE state WHEN 'running' THEN 0 ELSE 1 END, id ASC LIMIT 1",
            [],
            read_extraction,
        )
        .optional()?;
    let Some(mut job) = next else {
        return Ok(None);
    };
    if job.state == "waiting" {
        conn.execute(
            "UPDATE pose_extractions SET state = 'running', updated = ?1 WHERE id = ?2",
            params![now, job.id],
        )?;
        "running".clone_into(&mut job.state);
        job.updated = now;
    }
    Ok(Some(job))
}

/// Marks pose extraction `id` as completed with `pose_id`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn finish_extraction(
    conn: &Connection,
    id: i64,
    pose_id: i64,
    now: i64,
) -> Result<(), Refused> {
    conn.execute(
        "UPDATE pose_extractions SET state = 'done', pose_id = ?1, error = NULL, updated = ?2 \
         WHERE id = ?3",
        params![pose_id, now, id],
    )?;
    Ok(())
}

/// Marks pose extraction `id` as failed with `error`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn fail_extraction(conn: &Connection, id: i64, error: &str, now: i64) -> Result<(), Refused> {
    conn.execute(
        "UPDATE pose_extractions SET state = 'failed', error = ?1, updated = ?2 WHERE id = ?3",
        params![error, now, id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use serde_json::json;
    use std::io::Write as _;

    fn tiny_png() -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 4, 4);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("header");
        writer
            .write_image_data(&[100u8; 4 * 4 * 3])
            .expect("pixels");
        writer.finish().expect("finish");
        out
    }

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in entries {
                zip.start_file(*name, opts).expect("start");
                zip.write_all(data).expect("write");
            }
            zip.finish().expect("finish");
        }
        buf.into_inner()
    }

    #[test]
    fn filename_classification_routes_openpose_depth_normal_and_preview() {
        assert_eq!(classify_filename("pose_01.png"), MapSlot::Openpose);
        assert_eq!(classify_filename("dir/OpenPose_Map.PNG"), MapSlot::Openpose);
        assert_eq!(classify_filename("depth_map.png"), MapSlot::Depth);
        assert_eq!(classify_filename("normal_view.webp"), MapSlot::Normal);
        assert_eq!(classify_filename("render_preview.jpg"), MapSlot::Preview);
    }

    #[test]
    fn zip_extraction_accepts_images_and_rejects_traversal_or_non_images() {
        let png = tiny_png();
        let good = make_zip(&[
            ("openpose.png", &png),
            ("depth.png", &png),
            ("normal.png", &png),
            ("preview.png", &png),
        ]);
        let extracted = extract_zip_images(&good).expect("good zip");
        assert_eq!(extracted.len(), 4);

        let traversal = make_zip(&[("../evil.png", &png)]);
        assert!(extract_zip_images(&traversal).is_err());

        let non_image = make_zip(&[("readme.txt", b"not an image")]);
        assert!(extract_zip_images(&non_image).is_err());
    }

    #[test]
    fn pose_crud_and_search_work() {
        let conn = db::memory();
        let doc = json!({
            "version": 1,
            "camera": { "position": [0, 1.4, 3.0], "target": [0, 1.0, 0], "fov": 40 },
            "actors": [{ "id": "a1", "rig": "mannequin", "root": { "position": [0,0,0], "rotation": [0,0,0,1] }, "bones": {} }]
        });
        assert!(validate_pose_json(&doc).is_ok());

        let created = create(
            &conn,
            &CreatePose {
                name: "立ちポーズ".into(),
                reading: "たちぽーず".into(),
                pose_json: Some(doc),
                tags: "standing, full body".into(),
                openpose_image: None,
                depth_image: None,
                normal_image: None,
                preview_image: None,
            },
            100,
        )
        .expect("create");
        assert_eq!(created.name, "立ちポーズ");
        assert_eq!(list(&conn, "たち").expect("search").len(), 1);
        assert_eq!(list(&conn, "full body").expect("search tags").len(), 1);
        assert_eq!(list(&conn, "sitting").expect("search miss").len(), 0);

        let updated = update(
            &conn,
            created.id,
            &UpdatePose {
                tags: Some("standing, looking at viewer".into()),
                ..UpdatePose::default()
            },
            200,
        )
        .expect("update");
        assert_eq!(updated.tags, "standing, looking at viewer");

        delete(&conn, created.id).expect("delete");
        assert!(get(&conn, created.id).expect("get").is_none());
    }

    #[test]
    fn sam3d_to_pose_doc_normalizes_quaternions_axis_angles_and_aliases() {
        let raw = json!({
            "global_orient": [0.0, 0.0, 0.0],
            "transl": [0.1, 0.2, 0.3],
            "rotations": {
                "pelvis": [0.0, 0.0, 0.0, 2.0],
                "l_shoulder": [0.0, 0.0, std::f64::consts::FRAC_PI_2],
                "right_elbow": [0.5, 0.5, 0.5, 0.5],
                "unknown_bone": [1.0, 0.0, 0.0, 0.0]
            },
            "camera": {
                "position": [0.0, 1.5, 3.2],
                "target": [0.0, 1.0, 0.0],
                "fov": 45.0
            }
        });
        let doc = sam3d_to_pose_doc(&raw).expect("valid conversion");
        assert!(validate_pose_json(&doc).is_ok());
        assert_eq!(doc["camera"]["fov"], json!(45.0));
        let actor = &doc["actors"][0];
        assert_eq!(actor["root"]["position"], json!([0.1, 0.2, 0.3]));
        assert_eq!(actor["bones"]["hips"], json!([0.0, 0.0, 0.0, 1.0]));
        let l_arm = actor["bones"]["leftUpperArm"].as_array().unwrap();
        let norm: f64 = l_arm
            .iter()
            .map(|v| v.as_f64().unwrap().powi(2))
            .sum::<f64>()
            .sqrt();
        assert!((norm - 1.0).abs() < 1e-6);
        assert!(l_arm[2].as_f64().unwrap() > 0.7);
        assert_eq!(
            actor["bones"].as_object().unwrap().len(),
            STANDARD_BONES.len()
        );

        assert!(sam3d_to_pose_doc(&json!({})).is_err());
        assert!(sam3d_to_pose_doc(&json!("not-an-object")).is_err());
        // Placeholder non-3D `joints` arrays must NOT silently produce a fake T-pose.
        assert!(sam3d_to_pose_doc(&json!({"joints": [0, 1, 2]})).is_err());
    }

    fn build_test_glb(gltf: &Value) -> Vec<u8> {
        let mut json_bytes = serde_json::to_vec(gltf).expect("serialize gltf");
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total_len = u32::try_from(12 + 8 + json_bytes.len()).expect("len");
        let chunk_len = u32::try_from(json_bytes.len()).expect("chunk len");
        let mut out = Vec::with_capacity(total_len as usize);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&total_len.to_le_bytes());
        out.extend_from_slice(&chunk_len.to_le_bytes());
        out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        out.extend_from_slice(&json_bytes);
        out
    }

    #[test]
    fn openpose_glb_to_pose_doc_solves_real_3d_bone_rotations() {
        // Right-handed Y-up skeleton with left arm raised straight up (+Y) and right knee bent forward (+Z).
        let gltf = json!({
            "asset": {"version": "2.0"},
            "nodes": [
                {"name": "openpose_Nose", "translation": [0.0, 1.62, 0.08]},
                {"name": "openpose_Neck", "translation": [0.0, 1.42, 0.0]},
                {"name": "openpose_RShoulder", "translation": [-0.17, 1.42, 0.0]},
                {"name": "openpose_RElbow", "translation": [-0.44, 1.42, 0.0]},
                {"name": "openpose_RWrist", "translation": [-0.68, 1.42, 0.0]},
                {"name": "openpose_LShoulder", "translation": [0.17, 1.42, 0.0]},
                {"name": "openpose_LElbow", "translation": [0.17, 1.69, 0.0]},
                {"name": "openpose_LWrist", "translation": [0.17, 1.93, 0.0]},
                {"name": "openpose_RHip", "translation": [-0.10, 0.94, 0.0]},
                {"name": "openpose_RKnee", "translation": [-0.10, 0.52, 0.0]},
                {"name": "openpose_RAnkle", "translation": [-0.10, 0.52, -0.40]},
                {"name": "openpose_LHip", "translation": [0.10, 0.94, 0.0]},
                {"name": "openpose_LKnee", "translation": [0.10, 0.52, 0.0]},
                {"name": "openpose_LAnkle", "translation": [0.10, 0.12, 0.0]},
                {"name": "openpose_REar", "translation": [-0.08, 1.62, 0.0]},
                {"name": "openpose_LEar", "translation": [0.08, 1.62, 0.0]},
            ]
        });
        let glb = build_test_glb(&gltf);
        let doc = openpose_glb_to_pose_doc(&glb).expect("valid openpose glb");
        assert!(validate_pose_json(&doc).is_ok());

        // Left upper arm raised from +X to +Y => +90 deg about +Z: [0, 0, ~0.707, ~0.707]
        let l_arm = doc["actors"][0]["bones"]["leftUpperArm"]
            .as_array()
            .unwrap();
        assert!(
            (l_arm[2].as_f64().unwrap() - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-4,
            "leftUpperArm z={l_arm:?}"
        );
        assert!(
            (l_arm[3].as_f64().unwrap() - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-4,
            "leftUpperArm w={l_arm:?}"
        );
        // Right arm stays in T-pose (-X) => identity [0, 0, 0, 1]
        let r_arm = doc["actors"][0]["bones"]["rightUpperArm"]
            .as_array()
            .unwrap();
        assert!(
            r_arm[3].as_f64().unwrap() > 0.999,
            "rightUpperArm={r_arm:?}"
        );
        // Right lower leg bent backward from -Y to -Z => non-identity +90 deg about +X
        let r_leg = doc["actors"][0]["bones"]["rightLowerLeg"]
            .as_array()
            .unwrap();
        assert!(
            r_leg[0].as_f64().unwrap().abs() > 0.7,
            "rightLowerLeg={r_leg:?}"
        );

        assert!(openpose_glb_to_pose_doc(b"not a glb").is_err());
    }

    #[test]
    fn sam3d_to_pose_doc_solves_mhr70_joint_positions_in_opencv_space() {
        // 70 MHR joints in OpenCV Y-down camera coordinates (+Y down, +Z into scene) with left arm
        // raised straight up (negative Y in OpenCV => +Y after unflip).
        let mut pts = vec![json!([0.0, 0.0, 2.0]); 70];
        pts[0] = json!([0.0, -0.68, 1.92]); // Nose
        pts[69] = json!([0.0, -0.48, 2.0]); // Neck
        pts[6] = json!([-0.17, -0.48, 2.0]); // RShoulder
        pts[8] = json!([-0.44, -0.48, 2.0]); // RElbow
        pts[41] = json!([-0.68, -0.48, 2.0]); // RWrist
        pts[5] = json!([0.17, -0.48, 2.0]); // LShoulder
        pts[7] = json!([0.17, -0.75, 2.0]); // LElbow (raised up!)
        pts[62] = json!([0.17, -0.99, 2.0]); // LWrist
        pts[10] = json!([-0.10, 0.0, 2.0]); // RHip
        pts[12] = json!([-0.10, 0.42, 2.0]); // RKnee
        pts[14] = json!([-0.10, 0.82, 2.0]); // RAnkle
        pts[9] = json!([0.10, 0.0, 2.0]); // LHip
        pts[11] = json!([0.10, 0.42, 2.0]); // LKnee
        pts[13] = json!([0.10, 0.82, 2.0]); // LAnkle
        let doc = sam3d_to_pose_doc(&json!({ "joint_positions": pts })).expect("mhr70 pose");
        assert!(validate_pose_json(&doc).is_ok());
        let l_arm = doc["actors"][0]["bones"]["leftUpperArm"]
            .as_array()
            .unwrap();
        assert!(
            (l_arm[2].as_f64().unwrap() - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-4,
            "unflipped leftUpperArm={l_arm:?}"
        );
    }

    #[test]
    fn unified_bone_name_map_matches_ts_bone_map() {
        for (raw, expected) in [
            ("mixamorigHips", Some("hips")),
            ("mixamorig:Spine1", Some("spine")),
            ("mixamorig:Spine2", Some("chest")),
            ("Spine3", Some("chest")),
            ("upperChest", Some("chest")),
            ("mixamorigLeftArm", Some("leftUpperArm")),
            ("mixamorig:LeftForeArm", Some("leftLowerArm")),
            ("mixamorigRightHand", Some("rightHand")),
            ("J_Bip_C_Hips", Some("hips")),
            ("J_Bip_L_Shoulder", Some("leftShoulder")),
            ("J_Bip_L_UpperArm", Some("leftUpperArm")),
            ("J_Bip_R_Shoulder", Some("rightShoulder")),
            ("J_Bip_R_Hand", Some("rightHand")),
            ("DEF-upper_arm.L", Some("leftUpperArm")),
            ("DEF-forearm.R", Some("rightLowerArm")),
            ("unirig_chest", Some("chest")),
            ("Bip01_L_Thigh", Some("leftUpperLeg")),
            ("L_Shoulder", Some("leftUpperArm")),
            ("LeftShoulder", Some("leftShoulder")),
            ("Hair_Back_01", None),
            ("", None),
        ] {
            assert_eq!(map_bone_name(raw), expected, "bone alias `{raw}`");
        }
    }
}
