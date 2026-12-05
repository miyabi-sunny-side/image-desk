//! HTTP routes for 3D poses: CRUD (`/api/poses`, `/api/poses/{id}`) and external PNG/ZIP import
//! (`/api/poses/import`).
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

use crate::Desk;
use crate::api::{Asking, Failure, Id, bad, unreadable};
use crate::poses::{self, CreatePose, MapSlot, Pose, UpdatePose};

/// Maximum body size for `POST /api/poses/import` (64 MiB).
const IMPORT_MAX: usize = 64 << 20;

pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/poses", get(list_poses).post(create_pose))
        .route(
            "/poses/import",
            post(import_pose).layer(DefaultBodyLimit::max(IMPORT_MAX)),
        )
        .route("/poses/extract", post(extract_pose))
        .route("/poses/extract/{id}", get(get_pose_extraction))
        .route(
            "/poses/{id}",
            get(get_pose).patch(update_pose).delete(delete_pose),
        )
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListQuery {
    #[serde(default)]
    q: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportQuery {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    tags: Option<String>,
}

async fn list_poses(
    State(desk): State<Desk>,
    Asking(query): Asking<ListQuery>,
) -> Result<Json<serde_json::Value>, Failure> {
    let poses = desk.jobs.list_poses(&query.q)?;
    Ok(Json(json!({ "poses": poses })))
}

async fn get_pose(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Pose>, Failure> {
    let pose = desk
        .jobs
        .pose(id)?
        .ok_or_else(|| Failure(StatusCode::NOT_FOUND, format!("there is no pose {id}")))?;
    Ok(Json(pose))
}

fn validate_create(input: &CreatePose) -> Result<(), Failure> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > poses::NAME_MAX {
        return Err(bad(format!(
            "name: must be 1 to {} characters",
            poses::NAME_MAX
        )));
    }
    crate::prompt::checked("tags", &input.tags).map_err(bad)?;
    if let Some(doc) = &input.pose_json {
        poses::validate_pose_json(doc).map_err(bad)?;
    }
    Ok(())
}

async fn create_pose(
    State(desk): State<Desk>,
    asked: Result<Json<CreatePose>, JsonRejection>,
) -> Result<(StatusCode, Json<Pose>), Failure> {
    let Json(input) = asked.map_err(|rejection| unreadable(&rejection))?;
    validate_create(&input)?;
    let pose = desk.jobs.create_pose(&input)?;
    Ok((StatusCode::CREATED, Json(pose)))
}

async fn update_pose(
    State(desk): State<Desk>,
    Id(id): Id,
    asked: Result<Json<UpdatePose>, JsonRejection>,
) -> Result<Json<Pose>, Failure> {
    let Json(patch) = asked.map_err(|rejection| unreadable(&rejection))?;
    if let Some(name) = &patch.name {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > poses::NAME_MAX {
            return Err(bad(format!(
                "name: must be 1 to {} characters",
                poses::NAME_MAX
            )));
        }
    }
    if let Some(tags) = &patch.tags {
        crate::prompt::checked("tags", tags).map_err(bad)?;
    }
    if let Some(Some(doc)) = &patch.pose_json {
        poses::validate_pose_json(doc).map_err(bad)?;
    }
    let pose = desk.jobs.update_pose(id, &patch)?;
    Ok(Json(pose))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtractAsked {
    picture: i64,
    #[serde(default)]
    name: Option<String>,
}

async fn extract_pose(
    State(desk): State<Desk>,
    asked: Result<Json<ExtractAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<poses::PoseExtraction>), Failure> {
    let Json(input) = asked.map_err(|rejection| unreadable(&rejection))?;
    if let Some(name) = &input.name {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > poses::NAME_MAX {
            return Err(bad(format!(
                "name: must be 1 to {} characters",
                poses::NAME_MAX
            )));
        }
    }
    crate::turnaround_routes::require_tool(&desk, image_desk_catalog::ToolKind::Sam3dBody).await?;
    let raw_name = input
        .name
        .unwrap_or_else(|| format!("SAM 3D Pose #{}", input.picture));
    let job = desk.jobs.create_pose_extraction(input.picture, &raw_name)?;
    Ok((StatusCode::ACCEPTED, Json(job)))
}

async fn get_pose_extraction(
    State(desk): State<Desk>,
    Id(id): Id,
) -> Result<Json<poses::PoseExtraction>, Failure> {
    let job = desk.jobs.pose_extraction(id)?.ok_or_else(|| {
        Failure(
            StatusCode::NOT_FOUND,
            format!("there is no pose extraction {id}"),
        )
    })?;
    Ok(Json(job))
}

async fn delete_pose(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.delete_pose(id)?;
    Ok(StatusCode::NO_CONTENT)
}

type MultipartPart = (String, Option<String>, Vec<u8>);

/// Parses a `multipart/form-data` body into `(field_name, filename, bytes)` parts.
fn parse_multipart(body: &[u8], boundary: &str) -> Result<Vec<MultipartPart>, String> {
    let delim = format!("--{boundary}").into_bytes();
    let mut parts = Vec::new();
    let mut pos = 0;
    while let Some(found) = find_bytes(&body[pos..], &delim) {
        let start = pos + found + delim.len();
        if body.get(start..start + 2) == Some(b"--") {
            break;
        }
        let header_start = if body.get(start..start + 2) == Some(b"\r\n") {
            start + 2
        } else if body.get(start..start + 1) == Some(b"\n") {
            start + 1
        } else {
            return Err("multipart: malformed boundary".into());
        };
        let next = find_bytes(&body[header_start..], &delim)
            .ok_or("multipart: missing closing boundary")?;
        let raw_part = &body[header_start..header_start + next];
        let raw_part = raw_part
            .strip_suffix(b"\r\n")
            .or_else(|| raw_part.strip_suffix(b"\n"))
            .unwrap_or(raw_part);
        let (head_end, sep_len) = find_bytes(raw_part, b"\r\n\r\n")
            .map(|i| (i, 4))
            .or_else(|| find_bytes(raw_part, b"\n\n").map(|i| (i, 2)))
            .ok_or("multipart: missing header terminator")?;
        let head = std::str::from_utf8(&raw_part[..head_end])
            .map_err(|_| "multipart: invalid header utf8")?;
        let data = raw_part[head_end + sep_len..].to_vec();
        let (name, filename) = parse_disposition(head);
        parts.push((name, filename, data));
        pos = header_start + next;
    }
    Ok(parts)
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn parse_disposition(headers: &str) -> (String, Option<String>) {
    let mut name = String::new();
    let mut filename = None;
    for line in headers.lines() {
        let lower = line.to_ascii_lowercase();
        if !lower.starts_with("content-disposition:") {
            continue;
        }
        for param in line.split(';').skip(1) {
            let Some((k, v)) = param.trim().split_once('=') else {
                continue;
            };
            let val = v.trim().trim_matches('"').to_owned();
            if k.eq_ignore_ascii_case("name") {
                name = val;
            } else if k.eq_ignore_ascii_case("filename") {
                filename = Some(val);
            }
        }
    }
    (name, filename)
}

fn extract_boundary(content_type: &str) -> Option<String> {
    for part in content_type.split(';').skip(1) {
        let (k, v) = part.trim().split_once('=')?;
        if k.eq_ignore_ascii_case("boundary") {
            return Some(v.trim().trim_matches('"').to_owned());
        }
    }
    None
}

fn stem_of(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .trim()
        .to_owned()
}

/// `POST /api/poses/import`: imports external PNG/JPEG/WebP files or a ZIP archive into
/// `control_images` and creates a `poses` record with automatic slot classification.
async fn import_pose(
    State(desk): State<Desk>,
    Asking(query): Asking<ImportQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<Pose>), Failure> {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let ct_lower = ct.to_ascii_lowercase();

    let mut name = query.name.unwrap_or_default();
    let mut tags = query.tags.unwrap_or_default();
    let mut images: Vec<(String, crate::picture::Imported)> = Vec::new();

    if ct_lower.starts_with("multipart/form-data") {
        let boundary = extract_boundary(&ct).ok_or_else(|| bad("multipart: missing boundary"))?;
        let parts = parse_multipart(&body, &boundary).map_err(bad)?;
        for (field, filename, data) in parts {
            if field == "name" && filename.is_none() {
                String::from_utf8_lossy(&data).trim().clone_into(&mut name);
            } else if field == "tags" && filename.is_none() {
                String::from_utf8_lossy(&data).trim().clone_into(&mut tags);
            } else if let Some(fname) = filename {
                if fname.to_ascii_lowercase().ends_with(".zip") || data.starts_with(b"PK\x03\x04") {
                    if name.is_empty() {
                        name = stem_of(&fname);
                    }
                    images.extend(poses::extract_zip_images(&data).map_err(bad)?);
                } else {
                    if name.is_empty() {
                        name = stem_of(&fname);
                    }
                    let kept = crate::picture::imported(&data)
                        .map_err(|e| bad(format!("{fname}: {e}")))?;
                    images.push((fname, kept));
                }
            }
        }
    } else if ct_lower.contains("zip") || body.starts_with(b"PK\x03\x04") {
        images = poses::extract_zip_images(&body).map_err(bad)?;
        if name.is_empty()
            && let Some(fname) = &query.filename
        {
            name = stem_of(fname);
        }
    } else if ct_lower.starts_with("image/") {
        let fname = query.filename.unwrap_or_else(|| "pose.png".to_owned());
        if name.is_empty() {
            name = stem_of(&fname);
        }
        let kept = crate::picture::imported(&body).map_err(bad)?;
        images.push((fname, kept));
    } else {
        return Err(Failure(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "expected image/*, application/zip, or multipart/form-data".into(),
        ));
    }

    if images.is_empty() {
        return Err(bad("import: no images provided"));
    }
    crate::prompt::checked("tags", &tags).map_err(bad)?;

    let mut openpose_image = None;
    let mut depth_image = None;
    let mut normal_image = None;
    let mut preview_image = None;

    for (fname, kept) in images {
        let saved = desk.jobs.add_control_image(&kept)?;
        match poses::classify_filename(&fname) {
            MapSlot::Openpose => openpose_image = Some(saved.id),
            MapSlot::Depth => depth_image = Some(saved.id),
            MapSlot::Normal => normal_image = Some(saved.id),
            MapSlot::Preview => {
                if preview_image.is_none() {
                    preview_image = Some(saved.id);
                }
            }
        }
    }
    if preview_image.is_none() {
        preview_image = openpose_image.or(depth_image).or(normal_image);
    }
    let unique = desk.jobs.unique_pose_name(&name)?;
    let pose = desk.jobs.create_pose(&CreatePose {
        name: unique,
        reading: String::new(),
        pose_json: None,
        tags,
        openpose_image,
        depth_image,
        normal_image,
        preview_image,
    })?;
    Ok((StatusCode::CREATED, Json(pose)))
}
