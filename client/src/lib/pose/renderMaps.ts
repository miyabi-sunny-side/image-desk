// Offscreen ControlNet map renderers: OpenPose (COCO-18), Depth (near white / far black),
// View-space Normal, and Preview PNG generation using the exact same 3D camera.
import * as THREE from "three";

import type { MannequinRig } from "./skeleton";

export interface RenderMapOptions {
  openpose: boolean;
  depth: boolean;
  normal: boolean;
  preview: boolean;
  includeFace?: boolean;
  includeHands?: boolean;
}

export interface RenderedMaps {
  openpose?: Blob;
  depth?: Blob;
  normal?: Blob;
  preview?: Blob;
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

function canvasToPng(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob !== null) resolve(blob);
      else reject(new Error("failed to encode PNG from canvas"));
    }, "image/png");
  });
}

function projectPoint(
  obj: THREE.Object3D,
  camera: THREE.PerspectiveCamera,
  width: number,
  height: number,
): [number, number] | null {
  const v = new THREE.Vector3();
  obj.getWorldPosition(v);
  v.project(camera);
  if (v.z < -1 || v.z > 1) {
    return null;
  }
  return [(v.x + 1) * 0.5 * width, (1 - v.y) * 0.5 * height];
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

  const kps: (THREE.Object3D | undefined)[] = [
    rig.landmarks.nose, // 0 Nose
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
    includeFace ? rig.landmarks.rightEye : undefined, // 14 REye
    includeFace ? rig.landmarks.leftEye : undefined, // 15 LEye
    includeFace ? rig.landmarks.rightEar : undefined, // 16 REar
    includeFace ? rig.landmarks.leftEar : undefined, // 17 LEar
  ];

  const projected = kps.map((obj) =>
    obj !== undefined ? projectPoint(obj, camera, width, height) : null,
  );
  const scale = Math.max(2, Math.min(width, height) / 140);

  ctx.lineCap = "round";
  ctx.lineWidth = scale * 1.4;
  for (let i = 0; i < COCO18_LIMBS.length; i++) {
    const [a, b] = COCO18_LIMBS[i];
    const pa = projected[a];
    const pb = projected[b];
    if (pa === null || pb === null) continue;
    ctx.strokeStyle = COCO18_COLORS[i % COCO18_COLORS.length];
    ctx.beginPath();
    ctx.moveTo(pa[0], pa[1]);
    ctx.lineTo(pb[0], pb[1]);
    ctx.stroke();
  }

  if (includeHands) {
    for (const [wrist, tip] of [
      [rig.bones.leftHand, rig.landmarks.leftHandTip],
      [rig.bones.rightHand, rig.landmarks.rightHandTip],
    ] as const) {
      const pw = projectPoint(wrist, camera, width, height);
      const pt =
        tip !== undefined ? projectPoint(tip, camera, width, height) : null;
      if (pw !== null && pt !== null) {
        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = scale * 0.9;
        ctx.beginPath();
        ctx.moveTo(pw[0], pw[1]);
        ctx.lineTo(pt[0], pt[1]);
        ctx.stroke();
      }
    }
  }

  for (let i = 0; i < projected.length; i++) {
    const p = projected[i];
    if (p === null) continue;
    ctx.fillStyle = COCO18_COLORS[i % COCO18_COLORS.length];
    ctx.beginPath();
    ctx.arc(p[0], p[1], scale * 0.95, 0, Math.PI * 2);
    ctx.fill();
  }

  return canvasToPng(canvas);
}

function makeDepthMaterial(
  nearDist: number,
  farDist: number,
): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({
    uniforms: {
      uNear: { value: nearDist },
      uFar: { value: farDist },
    },
    vertexShader: `
      varying float vDepth;
      void main() {
        vec4 mvPosition = modelViewMatrix * vec4(position, 1.0);
        vDepth = -mvPosition.z;
        gl_Position = projectionMatrix * mvPosition;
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

function makeNormalMaterial(): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({
    vertexShader: `
      varying vec3 vNormal;
      void main() {
        vNormal = normalize(normalMatrix * normal);
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
      }
    `,
    fragmentShader: `
      varying vec3 vNormal;
      void main() {
        vec3 n = normalize(vNormal) * 0.5 + 0.5;
        gl_FragColor = vec4(n, 1.0);
      }
    `,
  });
}

/** Renders the requested ControlNet maps at `(width, height)` from `sourceCamera`. */
export async function renderPoseMaps(
  rig: MannequinRig,
  sourceCamera: THREE.PerspectiveCamera,
  width: number,
  height: number,
  options: RenderMapOptions,
): Promise<RenderedMaps> {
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

    // Clone rig meshes into a clean offscreen scene (no grid or gizmos)
    const scene = new THREE.Scene();
    const cloneRoot = rig.root.clone(true);
    scene.add(cloneRoot);
    const hemi = new THREE.HemisphereLight(0xffffff, 0x3a4048, 0.9);
    const dir = new THREE.DirectionalLight(0xffffff, 1.1);
    dir.position.set(2.5, 4.0, 3.0);
    scene.add(hemi, dir);

    // Compute camera-relative depth bounds of the figure
    const box = new THREE.Box3().setFromObject(cloneRoot);
    const center = box.getCenter(new THREE.Vector3());
    const radius = box.getBoundingSphere(new THREE.Sphere()).radius;
    const centerDist = cam.position.distanceTo(center);
    const nearDist = Math.max(0.1, centerDist - radius * 1.15);
    const farDist = centerDist + radius * 1.15;

    if (options.preview) {
      scene.overrideMaterial = null;
      renderer.setClearColor(0x161a1e, 1);
      renderer.render(scene, cam);
      out.preview = await canvasToPng(offCanvas);
    }

    if (options.depth) {
      const depthMat = makeDepthMaterial(nearDist, farDist);
      scene.overrideMaterial = depthMat;
      renderer.setClearColor(0x000000, 1);
      renderer.render(scene, cam);
      out.depth = await canvasToPng(offCanvas);
      depthMat.dispose();
    }

    if (options.normal) {
      const normalMat = makeNormalMaterial();
      scene.overrideMaterial = normalMat;
      renderer.setClearColor(0x000000, 1);
      renderer.render(scene, cam);
      out.normal = await canvasToPng(offCanvas);
      normalMat.dispose();
    }

    renderer.dispose();
  }

  return out;
}
