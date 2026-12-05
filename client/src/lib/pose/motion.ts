// Procedural MIT-licensed preset motion clips, pure quaternion-slerp frame extraction,
// and BVH / VRMA loader adapters.
import {
  BONE_NAMES,
  IDENTITY_QUAT,
  defaultCamera,
  eulerToQuat,
  quatSlerp,
  vec3Lerp,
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

/** Maps common BVH joint names to our canonical `BONE_NAMES`. */
function canonicalBvhBone(raw: string): string | null {
  const k = raw.toLowerCase().replace(/[^a-z0-9]/g, "");
  const map: Record<string, string> = {
    hips: "hips",
    pelvis: "hips",
    spine: "spine",
    spine1: "chest",
    chest: "chest",
    neck: "neck",
    head: "head",
    leftshoulder: "leftShoulder",
    lshoulder: "leftShoulder",
    leftarm: "leftUpperArm",
    leftupperarm: "leftUpperArm",
    larm: "leftUpperArm",
    leftforearm: "leftLowerArm",
    leftlowerarm: "leftLowerArm",
    lforearm: "leftLowerArm",
    lefthand: "leftHand",
    rightshoulder: "rightShoulder",
    rshoulder: "rightShoulder",
    rightarm: "rightUpperArm",
    rightupperarm: "rightUpperArm",
    rarm: "rightUpperArm",
    rightforearm: "rightLowerArm",
    rightlowerarm: "rightLowerArm",
    rforearm: "rightLowerArm",
    righthand: "rightHand",
    leftupleg: "leftUpperLeg",
    leftupperleg: "leftUpperLeg",
    lthigh: "leftUpperLeg",
    leftleg: "leftLowerLeg",
    leftlowerleg: "leftLowerLeg",
    lshin: "leftLowerLeg",
    leftfoot: "leftFoot",
    rightupleg: "rightUpperLeg",
    rightupperleg: "rightUpperLeg",
    rthigh: "rightUpperLeg",
    rightleg: "rightLowerLeg",
    rightlowerleg: "rightLowerLeg",
    rshin: "rightLowerLeg",
    rightfoot: "rightFoot",
  };
  return map[k] ?? null;
}

/**
 * Pure BVH text parser adapter: extracts joint channels and frame data into a `MotionClip`
 * so `.bvh` files can be scrubbed and extracted into static poses.
 */
export function parseBvhText(text: string, name = "BVH Motion"): MotionClip {
  const lines = text.split(/\r?\n/).map((l) => l.trim());
  const joints: { name: string | null; channels: string[] }[] = [];
  let currentJoint: string | null = null;
  let motionIdx = -1;

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line === "MOTION") {
      motionIdx = i;
      break;
    }
    const jMatch = /^(?:ROOT|JOINT)\s+(\S+)/i.exec(line);
    if (jMatch) {
      currentJoint = canonicalBvhBone(jMatch[1]);
      continue;
    }
    if (/^End\s+Site/i.test(line)) {
      currentJoint = null;
      continue;
    }
    const cMatch = /^CHANNELS\s+(\d+)\s+(.+)$/i.exec(line);
    if (cMatch) {
      joints.push({
        name: currentJoint,
        channels: cMatch[2].trim().split(/\s+/),
      });
    }
  }

  let frameTime = 1 / 30;
  const keyframes: MotionKeyframe[] = [];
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
      for (const joint of joints) {
        let rx = 0;
        let ry = 0;
        let rz = 0;
        for (const ch of joint.channels) {
          const val = nums[cursor++] ?? 0;
          const lower = ch.toLowerCase();
          if (lower === "xrotation") rx = deg(val);
          else if (lower === "yrotation") ry = deg(val);
          else if (lower === "zrotation") rz = deg(val);
        }
        if (joint.name !== null) {
          bones[joint.name] = eulerToQuat(rx, ry, rz);
        }
      }
      keyframes.push({ time: frameIndex * frameTime, bones });
      frameIndex++;
    }
  }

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
  const vrmAnims = (gltf.userData?.vrmAnimations ?? []) as {
    duration?: number;
    humanoidTracks?: {
      rotation?: Map<string, { times: Float32Array; values: Float32Array }>;
    };
  }[];
  const first = vrmAnims[0];
  const duration = first?.duration ?? 1.0;
  const tracks = first?.humanoidTracks?.rotation;
  const steps = Math.max(2, Math.min(120, Math.ceil(duration * 20)));
  const keyframes: MotionKeyframe[] = [];
  for (let i = 0; i <= steps; i++) {
    const t = (duration * i) / steps;
    const bones: Record<string, Quat> = {};
    if (tracks instanceof Map) {
      for (const [bone, track] of tracks.entries()) {
        const times = track.times;
        const vals = track.values;
        if (times.length === 0) continue;
        let idx = 0;
        while (idx < times.length - 1 && times[idx + 1] < t) {
          idx++;
        }
        const off = idx * 4;
        bones[bone] = [
          vals[off] ?? 0,
          vals[off + 1] ?? 0,
          vals[off + 2] ?? 0,
          vals[off + 3] ?? 1,
        ];
      }
    }
    keyframes.push({ time: t, bones });
  }
  return {
    id: `vrma-${Date.now()}`,
    name,
    duration,
    suggestedTags: "",
    keyframes,
  };
}
