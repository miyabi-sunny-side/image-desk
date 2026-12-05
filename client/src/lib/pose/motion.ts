// Procedural MIT-licensed preset motion clips, pure quaternion-slerp frame extraction,
// and BVH / VRMA loader adapters.
import { mapBoneName } from "./boneMap";
import {
  BONE_NAMES,
  IDENTITY_QUAT,
  axisAngleToQuat,
  defaultCamera,
  eulerToQuat,
  normalizeQuat,
  quatMultiply,
  quatSlerp,
  vec3Lerp,
  type BoneName,
  type PoseCamera,
  type PoseDocument,
  type Quat,
  type Vec3,
} from "./schema";

export interface MotionKeyframe {
  /** Timestamp in seconds. */
  time: number;
  rootPosition?: Vec3;
  rootRotation?: Quat;
  bones: Record<string, Quat>;
}

export interface MotionClip {
  id: string;
  name: string;
  duration: number;
  suggestedTags: string;
  keyframes: MotionKeyframe[];
}

function deg(d: number): number {
  return (d * Math.PI) / 180;
}

function q(rx: number, ry: number, rz: number): Quat {
  return eulerToQuat(deg(rx), deg(ry), deg(rz));
}

/** 10 built-in MIT procedural preset motions. */
export const PRESET_MOTIONS: readonly MotionClip[] = [
  {
    id: "standing",
    name: "立ち（呼吸）",
    duration: 2.0,
    suggestedTags: "standing, full body",
    keyframes: [
      {
        time: 0,
        bones: {
          leftUpperArm: q(0, 0, -72),
          rightUpperArm: q(0, 0, 72),
          leftLowerArm: q(0, 0, -8),
          rightLowerArm: q(0, 0, 8),
        },
      },
      {
        time: 1.0,
        bones: {
          chest: q(-3, 0, 0),
          leftUpperArm: q(0, 0, -68),
          rightUpperArm: q(0, 0, 68),
          leftLowerArm: q(0, 0, -10),
          rightLowerArm: q(0, 0, 10),
        },
      },
      {
        time: 2.0,
        bones: {
          leftUpperArm: q(0, 0, -72),
          rightUpperArm: q(0, 0, 72),
          leftLowerArm: q(0, 0, -8),
          rightLowerArm: q(0, 0, 8),
        },
      },
    ],
  },
  {
    id: "walk",
    name: "歩き",
    duration: 1.2,
    suggestedTags: "walking, full body, dynamic pose",
    keyframes: [
      {
        time: 0,
        rootPosition: [0, 0, 0],
        bones: {
          leftUpperLeg: q(-28, 0, 0),
          leftLowerLeg: q(15, 0, 0),
          rightUpperLeg: q(25, 0, 0),
          rightLowerLeg: q(20, 0, 0),
          leftUpperArm: q(25, 0, -70),
          rightUpperArm: q(-25, 0, 70),
          leftLowerArm: q(-20, 0, 0),
          rightLowerArm: q(-25, 0, 0),
        },
      },
      {
        time: 0.6,
        rootPosition: [0, 0.03, 0],
        bones: {
          leftUpperLeg: q(25, 0, 0),
          leftLowerLeg: q(20, 0, 0),
          rightUpperLeg: q(-28, 0, 0),
          rightLowerLeg: q(15, 0, 0),
          leftUpperArm: q(-25, 0, -70),
          rightUpperArm: q(25, 0, 70),
          leftLowerArm: q(-25, 0, 0),
          rightLowerArm: q(-20, 0, 0),
        },
      },
      {
        time: 1.2,
        rootPosition: [0, 0, 0],
        bones: {
          leftUpperLeg: q(-28, 0, 0),
          leftLowerLeg: q(15, 0, 0),
          rightUpperLeg: q(25, 0, 0),
          rightLowerLeg: q(20, 0, 0),
          leftUpperArm: q(25, 0, -70),
          rightUpperArm: q(-25, 0, 70),
          leftLowerArm: q(-20, 0, 0),
          rightLowerArm: q(-25, 0, 0),
        },
      },
    ],
  },
  {
    id: "sit",
    name: "座り",
    duration: 1.0,
    suggestedTags: "sitting, full body",
    keyframes: [
      {
        time: 0,
        rootPosition: [0, -0.35, 0],
        bones: {
          spine: q(5, 0, 0),
          leftUpperLeg: q(-85, 5, 0),
          leftLowerLeg: q(85, 0, 0),
          rightUpperLeg: q(-85, -5, 0),
          rightLowerLeg: q(85, 0, 0),
          leftUpperArm: q(-10, 0, -68),
          rightUpperArm: q(-10, 0, 68),
          leftLowerArm: q(-35, 0, 0),
          rightLowerArm: q(-35, 0, 0),
        },
      },
      {
        time: 1.0,
        rootPosition: [0, -0.35, 0],
        bones: {
          spine: q(8, 0, 0),
          head: q(5, 8, 0),
          leftUpperLeg: q(-85, 5, 0),
          leftLowerLeg: q(85, 0, 0),
          rightUpperLeg: q(-85, -5, 0),
          rightLowerLeg: q(85, 0, 0),
          leftUpperArm: q(-12, 0, -65),
          rightUpperArm: q(-12, 0, 65),
          leftLowerArm: q(-40, 0, 0),
          rightLowerArm: q(-40, 0, 0),
        },
      },
    ],
  },
  {
    id: "look-back",
    name: "振り向き",
    duration: 1.5,
    suggestedTags: "looking back, over shoulder, standing",
    keyframes: [
      {
        time: 0,
        rootRotation: q(0, 150, 0),
        bones: {
          spine: q(0, -15, 0),
          chest: q(0, -25, 0),
          neck: q(0, -25, 0),
          head: q(0, -35, 0),
          leftUpperArm: q(0, 0, -70),
          rightUpperArm: q(0, 0, 70),
        },
      },
      {
        time: 1.5,
        rootRotation: q(0, 140, 0),
        bones: {
          spine: q(0, -20, 0),
          chest: q(0, -35, 0),
          neck: q(0, -30, 0),
          head: q(-5, -45, 5),
          leftUpperArm: q(10, 0, -68),
          rightUpperArm: q(-10, 0, 65),
        },
      },
    ],
  },
  {
    id: "jump",
    name: "ジャンプ",
    duration: 1.0,
    suggestedTags: "jumping, airborne, dynamic pose",
    keyframes: [
      {
        time: 0,
        rootPosition: [0, -0.15, 0],
        bones: {
          spine: q(15, 0, 0),
          leftUpperLeg: q(-45, 0, 0),
          leftLowerLeg: q(65, 0, 0),
          rightUpperLeg: q(-45, 0, 0),
          rightLowerLeg: q(65, 0, 0),
          leftUpperArm: q(30, 0, -60),
          rightUpperArm: q(30, 0, 60),
        },
      },
      {
        time: 0.5,
        rootPosition: [0, 0.35, 0],
        bones: {
          spine: q(-10, 0, 0),
          leftUpperLeg: q(-35, 0, 0),
          leftLowerLeg: q(75, 0, 0),
          rightUpperLeg: q(20, 0, 0),
          rightLowerLeg: q(50, 0, 0),
          leftUpperArm: q(-130, 0, -20),
          rightUpperArm: q(-130, 0, 20),
          leftLowerArm: q(-20, 0, 0),
          rightLowerArm: q(-20, 0, 0),
        },
      },
      {
        time: 1.0,
        rootPosition: [0, 0, 0],
        bones: {
          leftUpperArm: q(0, 0, -72),
          rightUpperArm: q(0, 0, 72),
        },
      },
    ],
  },
  {
    id: "wave",
    name: "手を振る",
    duration: 1.2,
    suggestedTags: "waving, raised arm, smiling, looking at viewer",
    keyframes: [
      {
        time: 0,
        bones: {
          leftUpperArm: q(0, 0, -72),
          rightUpperArm: q(-10, 0, -50),
          rightLowerArm: q(0, 0, -75),
          head: q(0, 0, -6),
        },
      },
      {
        time: 0.6,
        bones: {
          leftUpperArm: q(0, 0, -72),
          rightUpperArm: q(-10, 0, -55),
          rightLowerArm: q(0, 0, -105),
          head: q(0, 0, 6),
        },
      },
      {
        time: 1.2,
        bones: {
          leftUpperArm: q(0, 0, -72),
          rightUpperArm: q(-10, 0, -50),
          rightLowerArm: q(0, 0, -75),
          head: q(0, 0, -6),
        },
      },
    ],
  },
  {
    id: "run",
    name: "走り",
    duration: 0.8,
    suggestedTags: "running, leaning forward, dynamic pose",
    keyframes: [
      {
        time: 0,
        rootPosition: [0, 0.05, 0],
        bones: {
          spine: q(18, 0, 0),
          leftUpperLeg: q(-55, 0, 0),
          leftLowerLeg: q(65, 0, 0),
          rightUpperLeg: q(45, 0, 0),
          rightLowerLeg: q(55, 0, 0),
          leftUpperArm: q(50, 0, -65),
          leftLowerArm: q(-80, 0, 0),
          rightUpperArm: q(-55, 0, 65),
          rightLowerArm: q(-85, 0, 0),
        },
      },
      {
        time: 0.4,
        rootPosition: [0, 0.08, 0],
        bones: {
          spine: q(18, 0, 0),
          leftUpperLeg: q(45, 0, 0),
          leftLowerLeg: q(55, 0, 0),
          rightUpperLeg: q(-55, 0, 0),
          rightLowerLeg: q(65, 0, 0),
          leftUpperArm: q(-55, 0, -65),
          leftLowerArm: q(-85, 0, 0),
          rightUpperArm: q(50, 0, 65),
          rightLowerArm: q(-80, 0, 0),
        },
      },
      {
        time: 0.8,
        rootPosition: [0, 0.05, 0],
        bones: {
          spine: q(18, 0, 0),
          leftUpperLeg: q(-55, 0, 0),
          leftLowerLeg: q(65, 0, 0),
          rightUpperLeg: q(45, 0, 0),
          rightLowerLeg: q(55, 0, 0),
          leftUpperArm: q(50, 0, -65),
          leftLowerArm: q(-80, 0, 0),
          rightUpperArm: q(-55, 0, 65),
          rightLowerArm: q(-85, 0, 0),
        },
      },
    ],
  },
  {
    id: "crouch",
    name: "しゃがみ",
    duration: 1.0,
    suggestedTags: "squatting, crouching, full body",
    keyframes: [
      {
        time: 0,
        rootPosition: [0, -0.45, 0],
        bones: {
          spine: q(20, 0, 0),
          leftUpperLeg: q(-115, 10, 0),
          leftLowerLeg: q(125, 0, 0),
          rightUpperLeg: q(-115, -10, 0),
          rightLowerLeg: q(125, 0, 0),
          leftUpperArm: q(-25, 0, -65),
          rightUpperArm: q(-25, 0, 65),
          leftLowerArm: q(-45, 0, 0),
          rightLowerArm: q(-45, 0, 0),
        },
      },
      {
        time: 1.0,
        rootPosition: [0, -0.45, 0],
        bones: {
          spine: q(20, 0, 0),
          head: q(-12, 0, 0),
          leftUpperLeg: q(-115, 10, 0),
          leftLowerLeg: q(125, 0, 0),
          rightUpperLeg: q(-115, -10, 0),
          rightLowerLeg: q(125, 0, 0),
          leftUpperArm: q(-25, 0, -65),
          rightUpperArm: q(-25, 0, 65),
          leftLowerArm: q(-45, 0, 0),
          rightLowerArm: q(-45, 0, 0),
        },
      },
    ],
  },
  {
    id: "arms-crossed",
    name: "腕組み",
    duration: 1.0,
    suggestedTags: "crossed arms, standing, confident",
    keyframes: [
      {
        time: 0,
        bones: {
          chest: q(-5, 0, 0),
          leftUpperArm: q(-40, 35, -55),
          leftLowerArm: q(-70, 55, 0),
          rightUpperArm: q(-40, -35, 55),
          rightLowerArm: q(-70, -55, 0),
        },
      },
      {
        time: 1.0,
        bones: {
          chest: q(-5, 5, 0),
          head: q(0, -5, 4),
          leftUpperArm: q(-40, 35, -55),
          leftLowerArm: q(-70, 55, 0),
          rightUpperArm: q(-40, -35, 55),
          rightLowerArm: q(-70, -55, 0),
        },
      },
    ],
  },
  {
    id: "peace-sign",
    name: "ピース",
    duration: 1.0,
    suggestedTags: "v, peace sign, standing, looking at viewer",
    keyframes: [
      {
        time: 0,
        bones: {
          head: q(0, 0, -8),
          leftUpperArm: q(0, 0, -72),
          rightUpperArm: q(-45, -15, 45),
          rightLowerArm: q(-95, 0, 0),
          leftUpperLeg: q(0, 0, -5),
          rightUpperLeg: q(-8, 0, 5),
        },
      },
      {
        time: 1.0,
        bones: {
          head: q(0, 0, -10),
          leftUpperArm: q(0, 0, -72),
          rightUpperArm: q(-50, -18, 42),
          rightLowerArm: q(-100, 0, 0),
          leftUpperLeg: q(0, 0, -5),
          rightUpperLeg: q(-8, 0, 5),
        },
      },
    ],
  },
];

/**
 * Pure frame extraction: samples `motion` at timestamp `time` (clamped to `[0, duration]`)
 * via quaternion slerp and returns a static `PoseDocument`.
 */
export function sampleMotion(
  motion: MotionClip,
  time: number,
  camera: PoseCamera = defaultCamera(),
): PoseDocument {
  const frames = motion.keyframes;
  const clamped = Math.max(0, Math.min(motion.duration, time));

  let prev = frames[0];
  let next = frames[frames.length - 1];
  for (let i = 0; i < frames.length - 1; i++) {
    if (clamped >= frames[i].time && clamped <= frames[i + 1].time) {
      prev = frames[i];
      next = frames[i + 1];
      break;
    }
  }
  const span = next.time - prev.time;
  const alpha = span > 1e-9 ? (clamped - prev.time) / span : 0;

  const rootPos = vec3Lerp(
    prev.rootPosition ?? [0, 0, 0],
    next.rootPosition ?? [0, 0, 0],
    alpha,
  );
  const rootRot = quatSlerp(
    prev.rootRotation ?? IDENTITY_QUAT,
    next.rootRotation ?? IDENTITY_QUAT,
    alpha,
  );

  const bones: Record<string, Quat> = {};
  for (const name of BONE_NAMES) {
    const qa = prev.bones[name] ?? IDENTITY_QUAT;
    const qb = next.bones[name] ?? IDENTITY_QUAT;
    bones[name] = quatSlerp(qa, qb, alpha);
  }

  return {
    version: 1,
    camera: {
      position: [...camera.position],
      target: [...camera.target],
      fov: camera.fov,
    },
    actors: [
      {
        id: "actor-1",
        rig: "mannequin",
        root: { position: rootPos, rotation: rootRot },
        bones,
      },
    ],
  };
}

/**
 * Pure BVH text parser adapter: extracts joint channels (honoring exact `CHANNELS` rotation
 * order and root translation) and frame data into a `MotionClip` so `.bvh` files can be
 * scrubbed and extracted into static poses.
 */
export function parseBvhText(text: string, name = "BVH Motion"): MotionClip {
  const lines = text.split(/\r?\n/).map((l) => l.trim());
  const joints: {
    name: BoneName | null;
    isRoot: boolean;
    channels: string[];
  }[] = [];
  let currentJoint: BoneName | null = null;
  let currentIsRoot = false;
  let rootOffset: Vec3 = [0, 0, 0];
  let maxOffsetAbs = 0;
  let motionIdx = -1;

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line === "MOTION") {
      motionIdx = i;
      break;
    }
    const jMatch = /^(ROOT|JOINT)\s+(\S+)/i.exec(line);
    if (jMatch) {
      currentIsRoot = jMatch[1].toUpperCase() === "ROOT";
      currentJoint = mapBoneName(jMatch[2]);
      continue;
    }
    if (/^End\s+Site/i.test(line)) {
      currentJoint = null;
      currentIsRoot = false;
      continue;
    }
    const oMatch = /^OFFSET\s+([\d.eE+-]+)\s+([\d.eE+-]+)\s+([\d.eE+-]+)/i.exec(
      line,
    );
    if (oMatch) {
      const ox = Number(oMatch[1]) || 0;
      const oy = Number(oMatch[2]) || 0;
      const oz = Number(oMatch[3]) || 0;
      maxOffsetAbs = Math.max(
        maxOffsetAbs,
        Math.abs(ox),
        Math.abs(oy),
        Math.abs(oz),
      );
      if (currentIsRoot) {
        rootOffset = [ox, oy, oz];
      }
      continue;
    }
    const cMatch = /^CHANNELS\s+(\d+)\s+(.+)$/i.exec(line);
    if (cMatch) {
      joints.push({
        name: currentJoint,
        isRoot: currentIsRoot,
        channels: cMatch[2].trim().split(/\s+/),
      });
    }
  }

  let frameTime = 1 / 30;
  const rawFrames: {
    time: number;
    rootPos: Vec3 | null;
    bones: Record<string, Quat>;
  }[] = [];
  let maxRootPosAbs = 0;

  if (motionIdx >= 0) {
    let dataStart = motionIdx + 1;
    for (let i = motionIdx + 1; i < lines.length; i++) {
      const ft = /^Frame\s+Time:\s*([\d.eE+-]+)/i.exec(lines[i]);
      if (ft) {
        frameTime = Math.max(0.001, Number(ft[1]) || 1 / 30);
        dataStart = i + 1;
        break;
      }
    }
    let frameIndex = 0;
    for (let i = dataStart; i < lines.length; i++) {
      const line = lines[i];
      if (!line) continue;
      const nums = line.split(/\s+/).map(Number);
      if (nums.some((n) => Number.isNaN(n))) continue;
      let cursor = 0;
      const bones: Record<string, Quat> = {};
      let rootPos: Vec3 | null = null;
      for (const joint of joints) {
        let q: Quat = [...IDENTITY_QUAT];
        let hasPos = false;
        let px = 0;
        let py = 0;
        let pz = 0;
        for (const ch of joint.channels) {
          const val = nums[cursor++] ?? 0;
          const lower = ch.toLowerCase();
          if (lower === "xposition") {
            px = val;
            hasPos = true;
          } else if (lower === "yposition") {
            py = val;
            hasPos = true;
          } else if (lower === "zposition") {
            pz = val;
            hasPos = true;
          } else if (lower === "xrotation") {
            q = quatMultiply(q, axisAngleToQuat([1, 0, 0], deg(val)));
          } else if (lower === "yrotation") {
            q = quatMultiply(q, axisAngleToQuat([0, 1, 0], deg(val)));
          } else if (lower === "zrotation") {
            q = quatMultiply(q, axisAngleToQuat([0, 0, 1], deg(val)));
          }
        }
        if (joint.isRoot && hasPos) {
          rootPos = [px, py, pz];
          maxRootPosAbs = Math.max(
            maxRootPosAbs,
            Math.abs(px),
            Math.abs(py),
            Math.abs(pz),
          );
        }
        if (joint.name !== null) {
          bones[joint.name] = q;
        }
      }
      rawFrames.push({ time: frameIndex * frameTime, rootPos, bones });
      frameIndex++;
    }
  }

  // Convert centimeter-scale BVH coordinates to meters and derive delta root translation.
  const posScale = maxOffsetAbs > 5 || maxRootPosAbs > 5 ? 0.01 : 1;
  const hasRootOffset =
    Math.hypot(rootOffset[0], rootOffset[1], rootOffset[2]) > 1e-6;
  const firstPos = rawFrames[0]?.rootPos ?? null;
  const basePos: Vec3 = hasRootOffset
    ? [
        rootOffset[0] * posScale,
        rootOffset[1] * posScale,
        rootOffset[2] * posScale,
      ]
    : firstPos !== null && Math.abs(firstPos[1] * posScale) > 0.5
      ? [firstPos[0] * posScale, firstPos[1] * posScale, firstPos[2] * posScale]
      : [0, 0, 0];

  const keyframes: MotionKeyframe[] = rawFrames.map((f) => ({
    time: f.time,
    ...(f.rootPos !== null
      ? {
          rootPosition: [
            f.rootPos[0] * posScale - basePos[0],
            f.rootPos[1] * posScale - basePos[1],
            f.rootPos[2] * posScale - basePos[2],
          ] as Vec3,
        }
      : {}),
    bones: f.bones,
  }));

  if (keyframes.length === 0) {
    keyframes.push({ time: 0, bones: {} });
  }
  return {
    id: `bvh-${Date.now()}`,
    name,
    duration: keyframes[keyframes.length - 1].time,
    suggestedTags: "",
    keyframes,
  };
}

export interface VrmaTrackData {
  times: ArrayLike<number>;
  values: ArrayLike<number>;
}

export interface VrmaAnimationLike {
  duration?: number;
  restHipsPosition?: { x: number; y: number; z: number };
  humanoidTracks?: {
    rotation?: Map<string, VrmaTrackData>;
    translation?: Map<string, VrmaTrackData>;
  };
}

/** Samples a quaternion keyframe track at timestamp `t` using spherical linear interpolation. */
function sampleQuatTrack(track: VrmaTrackData, t: number): Quat {
  const n = track.times.length;
  if (n === 0) {
    return [...IDENTITY_QUAT];
  }
  const readAt = (index: number): Quat => {
    const off = index * 4;
    return normalizeQuat([
      track.values[off] ?? 0,
      track.values[off + 1] ?? 0,
      track.values[off + 2] ?? 0,
      track.values[off + 3] ?? 1,
    ]);
  };
  if (n === 1 || t <= track.times[0]) {
    return readAt(0);
  }
  if (t >= track.times[n - 1]) {
    return readAt(n - 1);
  }
  let idx = 0;
  while (idx < n - 2 && track.times[idx + 1] < t) {
    idx++;
  }
  const t0 = track.times[idx];
  const t1 = track.times[idx + 1];
  const span = t1 - t0;
  const alpha = span > 1e-9 ? Math.max(0, Math.min(1, (t - t0) / span)) : 0;
  return quatSlerp(readAt(idx), readAt(idx + 1), alpha);
}

/** Samples a 3D vector keyframe track at timestamp `t` using linear interpolation. */
function sampleVec3Track(track: VrmaTrackData, t: number): Vec3 {
  const n = track.times.length;
  if (n === 0) {
    return [0, 0, 0];
  }
  const readAt = (index: number): Vec3 => {
    const off = index * 3;
    return [
      track.values[off] ?? 0,
      track.values[off + 1] ?? 0,
      track.values[off + 2] ?? 0,
    ];
  };
  if (n === 1 || t <= track.times[0]) {
    return readAt(0);
  }
  if (t >= track.times[n - 1]) {
    return readAt(n - 1);
  }
  let idx = 0;
  while (idx < n - 2 && track.times[idx + 1] < t) {
    idx++;
  }
  const t0 = track.times[idx];
  const t1 = track.times[idx + 1];
  const span = t1 - t0;
  const alpha = span > 1e-9 ? Math.max(0, Math.min(1, (t - t0) / span)) : 0;
  return vec3Lerp(readAt(idx), readAt(idx + 1), alpha);
}

/**
 * Pure adapter that converts a parsed `VRMAnimation` into a `MotionClip` using quaternion slerp
 * for bone rotations and linear interpolation for hip translation relative to `restHipsPosition`.
 */
export function extractVrmaClip(
  anim: VrmaAnimationLike | undefined,
  name = "VRMA Motion",
): MotionClip {
  const duration = Math.max(0, anim?.duration ?? 1.0);
  const rotTracks = anim?.humanoidTracks?.rotation;
  const transTrack = anim?.humanoidTracks?.translation?.get("hips");
  const restHips: Vec3 =
    anim?.restHipsPosition !== undefined
      ? [
          anim.restHipsPosition.x,
          anim.restHipsPosition.y,
          anim.restHipsPosition.z,
        ]
      : transTrack !== undefined && transTrack.times.length > 0
        ? sampleVec3Track(transTrack, transTrack.times[0])
        : [0, 0, 0];

  const steps = Math.max(2, Math.min(120, Math.ceil(duration * 20)));
  const keyframes: MotionKeyframe[] = [];
  for (let i = 0; i <= steps; i++) {
    const t = (duration * i) / steps;
    const bones: Record<string, Quat> = {};
    if (rotTracks instanceof Map) {
      for (const [rawBone, track] of rotTracks.entries()) {
        if (track.times.length === 0) continue;
        const std = mapBoneName(rawBone);
        if (std === null) continue;
        // Prefer direct `chest` track over `upperChest` if both are present.
        if (
          bones[std] !== undefined &&
          rawBone.toLowerCase() !== std.toLowerCase()
        ) {
          continue;
        }
        bones[std] = sampleQuatTrack(track, t);
      }
    }
    const frame: MotionKeyframe = { time: t, bones };
    if (transTrack !== undefined && transTrack.times.length > 0) {
      const hipsPos = sampleVec3Track(transTrack, t);
      frame.rootPosition = [
        hipsPos[0] - restHips[0],
        hipsPos[1] - restHips[1],
        hipsPos[2] - restHips[2],
      ];
    }
    keyframes.push(frame);
  }
  return {
    id: `vrma-${Date.now()}`,
    name,
    duration,
    suggestedTags: "",
    keyframes,
  };
}

/**
 * Dynamically imports `@pixiv/three-vrm-animation` and `GLTFLoader` to load a `.vrma` file
 * into a `MotionClip` without bloating the initial bundle.
 */
export async function loadVrmaClip(
  buffer: ArrayBuffer,
  name = "VRMA Motion",
): Promise<MotionClip> {
  const [{ GLTFLoader }, { VRMAnimationLoaderPlugin }] = await Promise.all([
    import("three/examples/jsm/loaders/GLTFLoader.js"),
    import("@pixiv/three-vrm-animation"),
  ]);
  const loader = new GLTFLoader();
  loader.register((parser) => new VRMAnimationLoaderPlugin(parser));
  const gltf = await loader.parseAsync(buffer, "");
  const vrmAnims = (gltf.userData?.vrmAnimations ?? []) as VrmaAnimationLike[];
  return extractVrmaClip(vrmAnims[0], name);
}
