// Pure 3D pose document schema, validation, JSON serialization, and quaternion math.
// Kept free of Three.js imports so unit tests run directly in the test DOM without WebGL.

export type Vec3 = [number, number, number];
export type Quat = [number, number, number, number];

export interface PoseCamera {
  position: Vec3;
  target: Vec3;
  fov: number;
}

export interface PoseActor {
  id: string;
  rig: "mannequin" | "vrm" | "custom";
  model_3d_id?: number;
  root: {
    position: Vec3;
    rotation: Quat;
  };
  bones: Record<string, Quat>;
}

export interface PoseDocument {
  version: 1;
  camera: PoseCamera;
  actors: PoseActor[];
}

export const BONE_NAMES = [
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
] as const;

export type BoneName = (typeof BONE_NAMES)[number];

export const IDENTITY_QUAT: Quat = [0, 0, 0, 1];

/** Converts XYZ Euler angles (radians) to a normalized quaternion `[x, y, z, w]`. */
export function eulerToQuat(rx: number, ry: number, rz: number): Quat {
  const c1 = Math.cos(rx / 2);
  const c2 = Math.cos(ry / 2);
  const c3 = Math.cos(rz / 2);
  const s1 = Math.sin(rx / 2);
  const s2 = Math.sin(ry / 2);
  const s3 = Math.sin(rz / 2);
  return normalizeQuat([
    s1 * c2 * c3 + c1 * s2 * s3,
    c1 * s2 * c3 - s1 * c2 * s3,
    c1 * c2 * s3 + s1 * s2 * c3,
    c1 * c2 * c3 - s1 * s2 * s3,
  ]);
}

/** Multiplies two quaternions `a * b` and normalizes the result. */
export function quatMultiply(a: Quat, b: Quat): Quat {
  return normalizeQuat([
    a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
    a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
    a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
    a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
  ]);
}

/** Converts an axis (unit vector) and angle (radians) to a unit quaternion. */
export function axisAngleToQuat(axis: Vec3, radians: number): Quat {
  const half = radians * 0.5;
  const s = Math.sin(half);
  return normalizeQuat([axis[0] * s, axis[1] * s, axis[2] * s, Math.cos(half)]);
}

/** Normalizes a quaternion to unit length. */
export function normalizeQuat(q: Quat): Quat {
  const len = Math.hypot(q[0], q[1], q[2], q[3]);
  if (len < 1e-12) {
    return [0, 0, 0, 1];
  }
  return [q[0] / len, q[1] / len, q[2] / len, q[3] / len];
}

/** Spherical linear interpolation between unit quaternions `a` and `b` at `t` in `[0, 1]`. */
export function quatSlerp(a: Quat, b: Quat, t: number): Quat {
  let bx = b[0];
  let by = b[1];
  let bz = b[2];
  let bw = b[3];
  let dot = a[0] * bx + a[1] * by + a[2] * bz + a[3] * bw;
  if (dot < 0) {
    dot = -dot;
    bx = -bx;
    by = -by;
    bz = -bz;
    bw = -bw;
  }
  if (dot > 0.9995) {
    return normalizeQuat([
      a[0] + t * (bx - a[0]),
      a[1] + t * (by - a[1]),
      a[2] + t * (bz - a[2]),
      a[3] + t * (bw - a[3]),
    ]);
  }
  const theta0 = Math.acos(Math.min(1, Math.max(-1, dot)));
  const sinTheta0 = Math.sin(theta0);
  const s0 = Math.sin((1 - t) * theta0) / sinTheta0;
  const s1 = Math.sin(t * theta0) / sinTheta0;
  return normalizeQuat([
    s0 * a[0] + s1 * bx,
    s0 * a[1] + s1 * by,
    s0 * a[2] + s1 * bz,
    s0 * a[3] + s1 * bw,
  ]);
}

/** Linear interpolation between two 3D vectors. */
export function vec3Lerp(a: Vec3, b: Vec3, t: number): Vec3 {
  return [
    a[0] + (b[0] - a[0]) * t,
    a[1] + (b[1] - a[1]) * t,
    a[2] + (b[2] - a[2]) * t,
  ];
}

/** Euclidean distance from `cam.target` to `cam.position`. */
export function cameraDistance(cam: PoseCamera): number {
  return Math.hypot(
    cam.position[0] - cam.target[0],
    cam.position[1] - cam.target[1],
    cam.position[2] - cam.target[2],
  );
}

/**
 * Returns a copy of `cam` whose `position` lies at radial `distance` from `cam.target` along
 * the existing camera direction, preserving rear/side/elevated viewpoints without warping.
 */
export function setCameraDistance(
  cam: PoseCamera,
  distance: number,
): PoseCamera {
  const d = Math.max(0.05, distance);
  const dx = cam.position[0] - cam.target[0];
  const dy = cam.position[1] - cam.target[1];
  const dz = cam.position[2] - cam.target[2];
  const len = Math.hypot(dx, dy, dz);
  const nx = len > 1e-6 ? dx / len : 0;
  const ny = len > 1e-6 ? dy / len : 0;
  const nz = len > 1e-6 ? dz / len : 1;
  return {
    position: [
      cam.target[0] + nx * d,
      cam.target[1] + ny * d,
      cam.target[2] + nz * d,
    ],
    target: [...cam.target],
    fov: cam.fov,
  };
}

/** Default camera framing a standing human figure. */
export function defaultCamera(): PoseCamera {
  return {
    position: [0, 1.15, 2.8],
    target: [0, 0.95, 0],
    fov: 40,
  };
}

/** Creates a default `PoseDocument` in either relaxed standing or T-pose. */
export function createDefaultPose(
  preset: "standing" | "t-pose" = "standing",
): PoseDocument {
  const bones: Record<string, Quat> = {};
  for (const name of BONE_NAMES) {
    bones[name] = [...IDENTITY_QUAT];
  }
  if (preset === "standing") {
    bones.leftUpperArm = eulerToQuat(0, 0, -1.25);
    bones.rightUpperArm = eulerToQuat(0, 0, 1.25);
    bones.leftLowerArm = eulerToQuat(0, 0, -0.15);
    bones.rightLowerArm = eulerToQuat(0, 0, 0.15);
  }
  return {
    version: 1,
    camera: defaultCamera(),
    actors: [
      {
        id: "actor-1",
        rig: "mannequin",
        root: {
          position: [0, 0, 0],
          rotation: [...IDENTITY_QUAT],
        },
        bones,
      },
    ],
  };
}

function isVec3(v: unknown): v is Vec3 {
  return (
    Array.isArray(v) &&
    v.length === 3 &&
    v.every((n) => typeof n === "number" && Number.isFinite(n))
  );
}

function isQuat(v: unknown): v is Quat {
  return (
    Array.isArray(v) &&
    v.length === 4 &&
    v.every((n) => typeof n === "number" && Number.isFinite(n))
  );
}

/** Validates an unknown value as a `PoseDocument`, returning `null` if invalid. */
export function validatePoseDocument(raw: unknown): PoseDocument | null {
  if (typeof raw !== "object" || raw === null) {
    return null;
  }
  const doc = raw as Record<string, unknown>;
  if (doc.version !== 1) {
    return null;
  }
  if (typeof doc.camera !== "object" || doc.camera === null) {
    return null;
  }
  const cam = doc.camera as Record<string, unknown>;
  if (
    !isVec3(cam.position) ||
    !isVec3(cam.target) ||
    typeof cam.fov !== "number" ||
    !Number.isFinite(cam.fov) ||
    cam.fov < 5 ||
    cam.fov > 150
  ) {
    return null;
  }
  if (!Array.isArray(doc.actors) || doc.actors.length === 0) {
    return null;
  }
  const actors: PoseActor[] = [];
  for (const item of doc.actors) {
    if (typeof item !== "object" || item === null) {
      return null;
    }
    const a = item as Record<string, unknown>;
    if (
      typeof a.id !== "string" ||
      (a.rig !== "mannequin" && a.rig !== "vrm" && a.rig !== "custom") ||
      typeof a.root !== "object" ||
      a.root === null ||
      typeof a.bones !== "object" ||
      a.bones === null
    ) {
      return null;
    }
    const root = a.root as Record<string, unknown>;
    if (!isVec3(root.position) || !isQuat(root.rotation)) {
      return null;
    }
    const bones: Record<string, Quat> = {};
    for (const [k, v] of Object.entries(a.bones as Record<string, unknown>)) {
      if (!isQuat(v)) {
        return null;
      }
      bones[k] = [v[0], v[1], v[2], v[3]];
    }
    actors.push({
      id: a.id,
      rig: a.rig,
      ...(typeof a.model_3d_id === "number"
        ? { model_3d_id: a.model_3d_id }
        : {}),
      root: {
        position: [root.position[0], root.position[1], root.position[2]],
        rotation: [
          root.rotation[0],
          root.rotation[1],
          root.rotation[2],
          root.rotation[3],
        ],
      },
      bones,
    });
  }
  return {
    version: 1,
    camera: {
      position: [cam.position[0], cam.position[1], cam.position[2]],
      target: [cam.target[0], cam.target[1], cam.target[2]],
      fov: cam.fov,
    },
    actors,
  };
}

/** Serializes a `PoseDocument` to JSON. */
export function serializePoseDocument(doc: PoseDocument): string {
  return JSON.stringify(doc);
}

/** Parses and validates a JSON string as a `PoseDocument`. */
export function parsePoseDocument(json: string): PoseDocument | null {
  try {
    return validatePoseDocument(JSON.parse(json));
  } catch {
    return null;
  }
}
