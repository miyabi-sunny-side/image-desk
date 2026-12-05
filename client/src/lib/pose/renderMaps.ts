// Offscreen ControlNet map renderers: OpenPose (COCO-18 + 21-point hands), Depth (near white /
// far black), View-space Normal, and Preview PNG generation using the exact same 3D camera.
import * as THREE from "three";

import type { MannequinRig } from "./skeleton";

export interface RenderMapOptions {
  openpose: boolean;
  depth: boolean;
  normal: boolean;
  preview: boolean;
  includeFace?: boolean;
  includeHands?: boolean;
  /** Optional custom 3D model root to render instead of the mannequin for depth/normal/preview. */
  customRoot?: THREE.Object3D | null;
  /** Optional hook invoked right before offscreen rendering (e.g. VRM update & bone sync). */
  beforeRender?: () => void;
}

export interface RenderedMaps {
  openpose?: Blob;
  depth?: Blob;
  normal?: Blob;
  preview?: Blob;
}

export interface OpenPoseSegment {
  from: [number, number];
  to: [number, number];
  color: string;
}

export interface OpenPosePoint {
  point: [number, number];
  color: string;
}

export interface OpenPoseDrawData {
  keypoints: ([number, number] | null)[];
  limbs: OpenPoseSegment[];
  handSegments: OpenPoseSegment[];
  handPoints: OpenPosePoint[];
}

// Official OpenPose COCO-18 keypoint and limb colors
const COCO18_COLORS = [
  "#ff0000",
  "#ff5500",
  "#ffaa00",
  "#ffff00",
  "#aaff00",
  "#55ff00",
  "#00ff00",
  "#00ff55",
  "#00ffaa",
  "#00ffff",
  "#00aaff",
  "#0055ff",
  "#0000ff",
  "#5500ff",
  "#aa00ff",
  "#ff00ff",
  "#ff00aa",
  "#ff0055",
] as const;

const COCO18_LIMBS: readonly [number, number][] = [
  [1, 2],
  [1, 5],
  [2, 3],
  [3, 4],
  [5, 6],
  [6, 7],
  [1, 8],
  [8, 9],
  [9, 10],
  [1, 11],
  [11, 12],
  [12, 13],
  [1, 0],
  [0, 14],
  [14, 16],
  [0, 15],
  [15, 17],
];

// Standard OpenPose 5-finger color ramp (thumb -> pinky)
const HAND_FINGER_COLORS = [
  "#ff0000",
  "#ffff00",
  "#00ff00",
  "#00aaff",
  "#aa00ff",
] as const;

// 5 fingers x 4 joint offsets in local left-hand space (+X toward fingertips, +Z toward thumb).
const FINGER_LOCAL_CHAINS: readonly (readonly [number, number, number][])[] = [
  // Thumb
  [
    [0.025, 0.01, 0.025],
    [0.048, 0.015, 0.042],
    [0.068, 0.018, 0.052],
    [0.085, 0.02, 0.058],
  ],
  // Index
  [
    [0.055, 0.012, 0.02],
    [0.082, 0.012, 0.02],
    [0.102, 0.011, 0.02],
    [0.118, 0.01, 0.02],
  ],
  // Middle
  [
    [0.058, 0.012, 0.005],
    [0.088, 0.012, 0.005],
    [0.11, 0.011, 0.005],
    [0.128, 0.01, 0.005],
  ],
  // Ring
  [
    [0.055, 0.01, -0.01],
    [0.082, 0.01, -0.01],
    [0.102, 0.009, -0.01],
    [0.118, 0.008, -0.01],
  ],
  // Pinky
  [
    [0.05, 0.007, -0.024],
    [0.072, 0.007, -0.024],
    [0.088, 0.006, -0.024],
    [0.102, 0.005, -0.024],
  ],
];

function canvasToPng(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob !== null) resolve(blob);
      else reject(new Error("failed to encode PNG from canvas"));
    }, "image/png");
  });
}

function projectWorldVector(
  worldPos: THREE.Vector3,
  camera: THREE.PerspectiveCamera,
  width: number,
  height: number,
): [number, number] | null {
  const v = worldPos.clone().project(camera);
  if (v.z < -1 || v.z > 1) {
    return null;
  }
  return [(v.x + 1) * 0.5 * width, (1 - v.y) * 0.5 * height];
}

function projectPoint(
  obj: THREE.Object3D,
  camera: THREE.PerspectiveCamera,
  width: number,
  height: number,
): [number, number] | null {
  const v = new THREE.Vector3();
  obj.getWorldPosition(v);
  return projectWorldVector(v, camera, width, height);
}

/**
 * Pure projection of OpenPose COCO-18 body + facial landmarks (with back-facing culling so rear
 * camera views never bleed face points through the head) and 5-finger OpenPose hand chains.
 */
export function computeOpenPoseDrawData(
  rig: MannequinRig,
  camera: THREE.PerspectiveCamera,
  width: number,
  height: number,
  options: { includeFace?: boolean; includeHands?: boolean } = {},
): OpenPoseDrawData {
  const includeFace = options.includeFace ?? true;
  const includeHands = options.includeHands ?? true;

  rig.root.updateMatrixWorld(true);
  camera.updateMatrixWorld(true);

  const headCenterWorld = new THREE.Vector3(0, 0.1, 0).applyMatrix4(
    rig.bones.head.matrixWorld,
  );
  const headQuat = rig.bones.head.getWorldQuaternion(new THREE.Quaternion());
  const headForward = new THREE.Vector3(0, 0, 1)
    .applyQuaternion(headQuat)
    .normalize();
  const toCamera = new THREE.Vector3()
    .subVectors(camera.position, headCenterWorld)
    .normalize();
  const frontFacing = headForward.dot(toCamera);

  const faceLandmarkIfVisible = (
    obj: THREE.Object3D | undefined,
    minFrontDot: number,
    minNormalDot: number,
  ): THREE.Object3D | undefined => {
    if (!includeFace || obj === undefined || frontFacing <= minFrontDot) {
      return undefined;
    }
    const worldPos = obj.getWorldPosition(new THREE.Vector3());
    const outward = worldPos.sub(headCenterWorld);
    if (outward.lengthSq() > 1e-8) {
      outward.normalize();
      if (outward.dot(toCamera) <= minNormalDot) {
        return undefined;
      }
    }
    return obj;
  };

  const kps: (THREE.Object3D | undefined)[] = [
    faceLandmarkIfVisible(rig.landmarks.nose, -0.15, -0.15), // 0 Nose
    rig.bones.neck, // 1 Neck
    rig.bones.rightUpperArm, // 2 RShoulder
    rig.bones.rightLowerArm, // 3 RElbow
    rig.bones.rightHand, // 4 RWrist
    rig.bones.leftUpperArm, // 5 LShoulder
    rig.bones.leftLowerArm, // 6 LElbow
    rig.bones.leftHand, // 7 LWrist
    rig.bones.rightUpperLeg, // 8 RHip
    rig.bones.rightLowerLeg, // 9 RKnee
    rig.bones.rightFoot, // 10 RAnkle
    rig.bones.leftUpperLeg, // 11 LHip
    rig.bones.leftLowerLeg, // 12 LKnee
    rig.bones.leftFoot, // 13 LAnkle
    faceLandmarkIfVisible(rig.landmarks.rightEye, -0.1, 0.05), // 14 REye
    faceLandmarkIfVisible(rig.landmarks.leftEye, -0.1, 0.05), // 15 LEye
    faceLandmarkIfVisible(rig.landmarks.rightEar, -0.15, -0.1), // 16 REar
    faceLandmarkIfVisible(rig.landmarks.leftEar, -0.15, -0.1), // 17 LEar
  ];

  const keypoints = kps.map((obj) =>
    obj !== undefined ? projectPoint(obj, camera, width, height) : null,
  );

  const limbs: OpenPoseSegment[] = [];
  for (let i = 0; i < COCO18_LIMBS.length; i++) {
    const [a, b] = COCO18_LIMBS[i];
    const pa = keypoints[a];
    const pb = keypoints[b];
    if (pa === null || pb === null) continue;
    limbs.push({
      from: pa,
      to: pb,
      color: COCO18_COLORS[i % COCO18_COLORS.length],
    });
  }

  const handSegments: OpenPoseSegment[] = [];
  const handPoints: OpenPosePoint[] = [];
  if (includeHands) {
    const hands: readonly { bone: THREE.Object3D; sign: 1 | -1 }[] = [
      { bone: rig.bones.leftHand, sign: 1 },
      { bone: rig.bones.rightHand, sign: -1 },
    ];
    for (const { bone, sign } of hands) {
      const wrist2d = projectPoint(bone, camera, width, height);
      if (wrist2d === null) continue;
      for (let f = 0; f < FINGER_LOCAL_CHAINS.length; f++) {
        const chain = FINGER_LOCAL_CHAINS[f];
        const color = HAND_FINGER_COLORS[f];
        let prev = wrist2d;
        for (const [lx, ly, lz] of chain) {
          const world = new THREE.Vector3(lx * sign, ly, lz).applyMatrix4(
            bone.matrixWorld,
          );
          const pt = projectWorldVector(world, camera, width, height);
          if (pt === null) {
            break;
          }
          handSegments.push({ from: prev, to: pt, color });
          handPoints.push({ point: pt, color });
          prev = pt;
        }
      }
    }
  }

  return { keypoints, limbs, handSegments, handPoints };
}

async function renderOpenPose(
  rig: MannequinRig,
  camera: THREE.PerspectiveCamera,
  width: number,
  height: number,
  includeFace: boolean,
  includeHands: boolean,
): Promise<Blob> {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (ctx === null) {
    throw new Error("2D canvas context unavailable");
  }
  ctx.fillStyle = "#000000";
  ctx.fillRect(0, 0, width, height);

  const data = computeOpenPoseDrawData(rig, camera, width, height, {
    includeFace,
    includeHands,
  });
  const scale = Math.max(2, Math.min(width, height) / 140);

  ctx.lineCap = "round";
  ctx.lineWidth = scale * 1.4;
  for (const seg of data.limbs) {
    ctx.strokeStyle = seg.color;
    ctx.beginPath();
    ctx.moveTo(seg.from[0], seg.from[1]);
    ctx.lineTo(seg.to[0], seg.to[1]);
    ctx.stroke();
  }

  if (data.handSegments.length > 0) {
    ctx.lineWidth = Math.max(1.5, scale * 0.45);
    for (const seg of data.handSegments) {
      ctx.strokeStyle = seg.color;
      ctx.beginPath();
      ctx.moveTo(seg.from[0], seg.from[1]);
      ctx.lineTo(seg.to[0], seg.to[1]);
      ctx.stroke();
    }
    const fingerRadius = Math.max(1.2, scale * 0.32);
    for (const hp of data.handPoints) {
      ctx.fillStyle = hp.color;
      ctx.beginPath();
      ctx.arc(hp.point[0], hp.point[1], fingerRadius, 0, Math.PI * 2);
      ctx.fill();
    }
  }

  for (let i = 0; i < data.keypoints.length; i++) {
    const p = data.keypoints[i];
    if (p === null) continue;
    ctx.fillStyle = COCO18_COLORS[i % COCO18_COLORS.length];
    ctx.beginPath();
    ctx.arc(p[0], p[1], scale * 0.95, 0, Math.PI * 2);
    ctx.fill();
  }

  return canvasToPng(canvas);
}

/**
 * Depth override material (near white, far black) supporting both static meshes and
 * GPU-deformed `SkinnedMesh` / morph-target meshes via Three.js shader chunks.
 */
export function makeDepthMaterial(
  nearDist: number,
  farDist: number,
): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({
    side: THREE.DoubleSide,
    uniforms: {
      uNear: { value: nearDist },
      uFar: { value: farDist },
    },
    vertexShader: `
      #include <common>
      #include <morphtarget_pars_vertex>
      #include <skinning_pars_vertex>
      varying float vDepth;
      void main() {
        #include <skinbase_vertex>
        #include <begin_vertex>
        #include <morphtarget_vertex>
        #include <skinning_vertex>
        #include <project_vertex>
        vDepth = -mvPosition.z;
      }
    `,
    fragmentShader: `
      uniform float uNear;
      uniform float uFar;
      varying float vDepth;
      void main() {
        float d = clamp(1.0 - (vDepth - uNear) / max(0.001, uFar - uNear), 0.0, 1.0);
        gl_FragColor = vec4(vec3(d), 1.0);
      }
    `,
  });
}

/**
 * View-space Normal override material supporting both static meshes and GPU-deformed
 * `SkinnedMesh` / morph-target meshes via Three.js shader chunks.
 */
export function makeNormalMaterial(): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({
    side: THREE.DoubleSide,
    vertexShader: `
      #include <common>
      #include <morphtarget_pars_vertex>
      #include <skinning_pars_vertex>
      varying vec3 vNormal;
      void main() {
        #include <beginnormal_vertex>
        #include <morphnormal_vertex>
        #include <skinbase_vertex>
        #include <skinnormal_vertex>
        #include <defaultnormal_vertex>
        vNormal = normalize(transformedNormal);
        #include <begin_vertex>
        #include <morphtarget_vertex>
        #include <skinning_vertex>
        #include <project_vertex>
      }
    `,
    fragmentShader: `
      varying vec3 vNormal;
      void main() {
        vec3 n = normalize(vNormal);
        if (!gl_FrontFacing) {
          n = -n;
        }
        gl_FragColor = vec4(n * 0.5 + 0.5, 1.0);
      }
    `,
  });
}

function updateSkinnedBounds(root: THREE.Object3D): void {
  root.updateMatrixWorld(true);
  root.traverse((obj) => {
    if ((obj as THREE.SkinnedMesh).isSkinnedMesh) {
      const skinned = obj as THREE.SkinnedMesh;
      skinned.skeleton?.update();
      skinned.computeBoundingBox();
    }
  });
}

function computeFigureBounds(
  targetRoot: THREE.Object3D,
  rig: MannequinRig,
  usingCustom: boolean,
): THREE.Box3 {
  if (usingCustom) {
    updateSkinnedBounds(targetRoot);
    return new THREE.Box3().setFromObject(targetRoot);
  }
  const box = new THREE.Box3();
  const bodyMeshes =
    rig.limbMeshes.length > 0
      ? rig.limbMeshes
      : rig.meshes.filter((m) => !rig.jointMarkers.has(m));
  for (const mesh of bodyMeshes) {
    mesh.updateMatrixWorld(true);
    box.expandByObject(mesh);
  }
  if (box.isEmpty()) {
    box.setFromObject(targetRoot);
  }
  return box;
}

/** Renders the requested ControlNet maps at `(width, height)` from `sourceCamera`. */
export async function renderPoseMaps(
  rig: MannequinRig,
  sourceCamera: THREE.PerspectiveCamera,
  width: number,
  height: number,
  options: RenderMapOptions,
): Promise<RenderedMaps> {
  options.beforeRender?.();

  const cam = sourceCamera.clone();
  cam.aspect = width / Math.max(1, height);
  cam.updateProjectionMatrix();
  cam.updateMatrixWorld(true);
  rig.root.updateMatrixWorld(true);

  const out: RenderedMaps = {};

  if (options.openpose) {
    out.openpose = await renderOpenPose(
      rig,
      cam,
      width,
      height,
      options.includeFace ?? true,
      options.includeHands ?? true,
    );
  }

  if (options.depth || options.normal || options.preview) {
    const offCanvas = document.createElement("canvas");
    offCanvas.width = width;
    offCanvas.height = height;
    const renderer = new THREE.WebGLRenderer({
      canvas: offCanvas,
      antialias: true,
      preserveDrawingBuffer: true,
    });
    renderer.setSize(width, height, false);

    const scene = new THREE.Scene();
    const hemi = new THREE.HemisphereLight(0xffffff, 0x3a4048, 0.9);
    const dir = new THREE.DirectionalLight(0xffffff, 1.1);
    dir.position.set(2.5, 4.0, 3.0);
    scene.add(hemi, dir);

    const customRoot = options.customRoot ?? null;
    const usingCustom = customRoot !== null;
    const targetRoot: THREE.Object3D = customRoot ?? rig.root;
    const origParent = targetRoot.parent;
    const origVisible = targetRoot.visible;
    const origMeshVisible = new Map<THREE.Mesh, boolean>();
    if (!usingCustom) {
      for (const mesh of rig.meshes) {
        origMeshVisible.set(mesh, mesh.visible);
      }
    }

    // Helper that synchronously moves `targetRoot` into `scene`, renders one pass, and restores
    // `targetRoot` back to `origParent` before returning so the live viewport never flickers.
    const renderPass = (
      overrideMaterial: THREE.Material | null,
      clearHex: number,
      hideJointMarkers: boolean,
    ) => {
      try {
        scene.add(targetRoot);
        targetRoot.visible = true;
        if (!usingCustom) {
          for (const mesh of rig.limbMeshes) {
            mesh.visible = true;
          }
          for (const joint of rig.jointMarkers.keys()) {
            joint.visible = !hideJointMarkers;
          }
        }
        updateSkinnedBounds(targetRoot);
        scene.overrideMaterial = overrideMaterial;
        renderer.setClearColor(clearHex, 1);
        renderer.render(scene, cam);
      } finally {
        scene.overrideMaterial = null;
        if (origParent !== null) {
          origParent.add(targetRoot);
        } else {
          scene.remove(targetRoot);
        }
        targetRoot.visible = origVisible;
        if (!usingCustom) {
          for (const [mesh, vis] of origMeshVisible.entries()) {
            mesh.visible = vis;
          }
        }
      }
    };

    try {
      const box = computeFigureBounds(targetRoot, rig, usingCustom);
      const center = box.isEmpty()
        ? new THREE.Vector3(0, 0.95, 0)
        : box.getCenter(new THREE.Vector3());
      const radius = box.isEmpty()
        ? 1.0
        : Math.max(0.25, box.getBoundingSphere(new THREE.Sphere()).radius);
      const centerDist = cam.position.distanceTo(center);
      const nearDist = Math.max(0.1, centerDist - radius * 1.15);
      const farDist = Math.max(nearDist + 0.1, centerDist + radius * 1.15);

      if (options.preview) {
        renderPass(null, 0x161a1e, true);
        out.preview = await canvasToPng(offCanvas);
      }

      if (options.depth) {
        const depthMat = makeDepthMaterial(nearDist, farDist);
        try {
          renderPass(depthMat, 0x000000, true);
          out.depth = await canvasToPng(offCanvas);
        } finally {
          depthMat.dispose();
        }
      }

      if (options.normal) {
        const normalMat = makeNormalMaterial();
        try {
          renderPass(normalMat, 0x000000, true);
          out.normal = await canvasToPng(offCanvas);
        } finally {
          normalMat.dispose();
        }
      }
    } finally {
      renderer.dispose();
      renderer.forceContextLoss();
    }
  }

  return out;
}
