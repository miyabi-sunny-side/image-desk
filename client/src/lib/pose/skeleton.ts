// Dynamically loaded Three.js procedural humanoid rig, FK/CCD-IK manipulation, and viewport.
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { TransformControls } from "three/examples/jsm/controls/TransformControls.js";

import { mapBoneName } from "./boneMap";
import {
  BONE_NAMES,
  type BoneName,
  type PoseCamera,
  type PoseDocument,
  type Quat,
} from "./schema";

export interface MannequinRig {
  root: THREE.Group;
  bones: Record<BoneName, THREE.Object3D>;
  meshes: THREE.Mesh[];
  jointMarkers: Map<THREE.Mesh, BoneName>;
  /** Extra anatomical landmarks (eyes/ears/nose/hand tips) attached to bones for OpenPose. */
  landmarks: Record<string, THREE.Object3D>;
}

interface BoneSpec {
  name: BoneName;
  parent: BoneName | null;
  offset: [number, number, number];
  /** Capsule/segment endpoint relative to this bone (draws limb geometry). */
  segmentTo?: [number, number, number];
  radius?: number;
}

const RIG_SPECS: readonly BoneSpec[] = [
  {
    name: "hips",
    parent: null,
    offset: [0, 0.94, 0],
    segmentTo: [0, 0.14, 0],
    radius: 0.11,
  },
  {
    name: "spine",
    parent: "hips",
    offset: [0, 0.14, 0],
    segmentTo: [0, 0.16, 0],
    radius: 0.1,
  },
  {
    name: "chest",
    parent: "spine",
    offset: [0, 0.16, 0],
    segmentTo: [0, 0.18, 0],
    radius: 0.12,
  },
  {
    name: "neck",
    parent: "chest",
    offset: [0, 0.18, 0],
    segmentTo: [0, 0.08, 0],
    radius: 0.045,
  },
  {
    name: "head",
    parent: "neck",
    offset: [0, 0.08, 0],
    segmentTo: [0, 0.2, 0],
    radius: 0.1,
  },

  {
    name: "leftShoulder",
    parent: "chest",
    offset: [0.06, 0.15, 0],
    segmentTo: [0.11, 0, 0],
    radius: 0.045,
  },
  {
    name: "leftUpperArm",
    parent: "leftShoulder",
    offset: [0.11, 0, 0],
    segmentTo: [0.27, 0, 0],
    radius: 0.045,
  },
  {
    name: "leftLowerArm",
    parent: "leftUpperArm",
    offset: [0.27, 0, 0],
    segmentTo: [0.24, 0, 0],
    radius: 0.038,
  },
  {
    name: "leftHand",
    parent: "leftLowerArm",
    offset: [0.24, 0, 0],
    segmentTo: [0.1, 0, 0],
    radius: 0.035,
  },

  {
    name: "rightShoulder",
    parent: "chest",
    offset: [-0.06, 0.15, 0],
    segmentTo: [-0.11, 0, 0],
    radius: 0.045,
  },
  {
    name: "rightUpperArm",
    parent: "rightShoulder",
    offset: [-0.11, 0, 0],
    segmentTo: [-0.27, 0, 0],
    radius: 0.045,
  },
  {
    name: "rightLowerArm",
    parent: "rightUpperArm",
    offset: [-0.27, 0, 0],
    segmentTo: [-0.24, 0, 0],
    radius: 0.038,
  },
  {
    name: "rightHand",
    parent: "rightLowerArm",
    offset: [-0.24, 0, 0],
    segmentTo: [-0.1, 0, 0],
    radius: 0.035,
  },

  {
    name: "leftUpperLeg",
    parent: "hips",
    offset: [0.095, -0.02, 0],
    segmentTo: [0, -0.42, 0],
    radius: 0.068,
  },
  {
    name: "leftLowerLeg",
    parent: "leftUpperLeg",
    offset: [0, -0.42, 0],
    segmentTo: [0, -0.4, 0],
    radius: 0.05,
  },
  {
    name: "leftFoot",
    parent: "leftLowerLeg",
    offset: [0, -0.4, 0],
    segmentTo: [0, -0.06, 0.14],
    radius: 0.04,
  },

  {
    name: "rightUpperLeg",
    parent: "hips",
    offset: [-0.095, -0.02, 0],
    segmentTo: [0, -0.42, 0],
    radius: 0.068,
  },
  {
    name: "rightLowerLeg",
    parent: "rightUpperLeg",
    offset: [0, -0.42, 0],
    segmentTo: [0, -0.4, 0],
    radius: 0.05,
  },
  {
    name: "rightFoot",
    parent: "rightLowerLeg",
    offset: [0, -0.4, 0],
    segmentTo: [0, -0.06, 0.14],
    radius: 0.04,
  },
];

/** Builds a procedural MIT-licensed humanoid mannequin rig with clickable joint markers. */
export function createMannequinRig(): MannequinRig {
  const root = new THREE.Group();
  root.name = "mannequin-root";

  const limbMat = new THREE.MeshStandardMaterial({
    color: 0xd8dce2,
    roughness: 0.55,
    metalness: 0.05,
  });
  const jointMat = new THREE.MeshStandardMaterial({
    color: 0x2fb59b,
    roughness: 0.4,
    metalness: 0.1,
  });

  const bones = {} as Record<BoneName, THREE.Object3D>;
  const meshes: THREE.Mesh[] = [];
  const jointMarkers = new Map<THREE.Mesh, BoneName>();

  for (const spec of RIG_SPECS) {
    const node = new THREE.Object3D();
    node.name = spec.name;
    node.position.set(...spec.offset);
    if (spec.parent === null) {
      root.add(node);
    } else {
      bones[spec.parent].add(node);
    }
    bones[spec.name] = node;

    const joint = new THREE.Mesh(
      new THREE.SphereGeometry(
        Math.max(0.032, (spec.radius ?? 0.04) * 0.72),
        14,
        10,
      ),
      jointMat.clone(),
    );
    joint.name = `joint-${spec.name}`;
    node.add(joint);
    meshes.push(joint);
    jointMarkers.set(joint, spec.name);

    if (spec.segmentTo !== undefined) {
      const end = new THREE.Vector3(...spec.segmentTo);
      const len = end.length();
      const radius = spec.radius ?? 0.045;
      const geo =
        spec.name === "head"
          ? new THREE.SphereGeometry(radius, 18, 14)
          : new THREE.CapsuleGeometry(
              radius,
              Math.max(0.01, len - radius * 1.4),
              8,
              12,
            );
      const limb = new THREE.Mesh(geo, limbMat);
      limb.position.copy(end).multiplyScalar(0.5);
      if (spec.name !== "head" && len > 1e-4) {
        const up = new THREE.Vector3(0, 1, 0);
        limb.quaternion.setFromUnitVectors(up, end.clone().normalize());
      }
      node.add(limb);
      meshes.push(limb);
    }
  }

  // Add facial landmarks on head for OpenPose COCO-18
  const landmarks: Record<string, THREE.Object3D> = {};
  const addLandmark = (
    parent: BoneName,
    key: string,
    pos: [number, number, number],
  ) => {
    const m = new THREE.Object3D();
    m.position.set(...pos);
    bones[parent].add(m);
    landmarks[key] = m;
  };
  addLandmark("head", "nose", [0, 0.1, 0.1]);
  addLandmark("head", "leftEye", [0.038, 0.13, 0.088]);
  addLandmark("head", "rightEye", [-0.038, 0.13, 0.088]);
  addLandmark("head", "leftEar", [0.095, 0.11, 0.01]);
  addLandmark("head", "rightEar", [-0.095, 0.11, 0.01]);
  addLandmark("leftHand", "leftHandTip", [0.1, 0, 0]);
  addLandmark("rightHand", "rightHandTip", [-0.1, 0, 0]);

  return { root, bones, meshes, jointMarkers, landmarks };
}

/** Applies a `PoseDocument` onto `rig` (first actor). */
export function applyPoseToRig(rig: MannequinRig, doc: PoseDocument): void {
  const actor = doc.actors[0];
  if (actor === undefined) {
    return;
  }
  rig.root.position.set(...actor.root.position);
  rig.root.quaternion.set(...actor.root.rotation);
  for (const name of BONE_NAMES) {
    const q = actor.bones[name];
    if (q !== undefined) {
      rig.bones[name].quaternion.set(q[0], q[1], q[2], q[3]);
    } else {
      rig.bones[name].quaternion.identity();
    }
  }
  rig.root.updateMatrixWorld(true);
}

/** Reads the current `rig` + `camera` state back into a `PoseDocument`. */
export function readPoseFromRig(
  rig: MannequinRig,
  camera: THREE.PerspectiveCamera,
  target: THREE.Vector3,
): PoseDocument {
  const bones: Record<string, Quat> = {};
  for (const name of BONE_NAMES) {
    const q = rig.bones[name].quaternion;
    bones[name] = [q.x, q.y, q.z, q.w];
  }
  return {
    version: 1,
    camera: {
      position: [camera.position.x, camera.position.y, camera.position.z],
      target: [target.x, target.y, target.z],
      fov: camera.fov,
    },
    actors: [
      {
        id: "actor-1",
        rig: "mannequin",
        root: {
          position: [
            rig.root.position.x,
            rig.root.position.y,
            rig.root.position.z,
          ],
          rotation: [
            rig.root.quaternion.x,
            rig.root.quaternion.y,
            rig.root.quaternion.z,
            rig.root.quaternion.w,
          ],
        },
        bones,
      },
    ],
  };
}

/** Simple Cyclic Coordinate Descent (CCD) IK solver for 2-bone limb chains (arm / leg). */
export function solveCcdIk(
  chain: readonly THREE.Object3D[],
  effector: THREE.Object3D,
  targetWorld: THREE.Vector3,
  iterations = 10,
): void {
  const effPos = new THREE.Vector3();
  const jointPos = new THREE.Vector3();
  const toEff = new THREE.Vector3();
  const toTarget = new THREE.Vector3();
  const invParentQuat = new THREE.Quaternion();
  const deltaWorld = new THREE.Quaternion();

  for (let iter = 0; iter < iterations; iter++) {
    for (let i = chain.length - 1; i >= 0; i--) {
      const joint = chain[i];
      joint.updateMatrixWorld(true);
      effector.getWorldPosition(effPos);
      if (effPos.distanceTo(targetWorld) < 0.005) {
        return;
      }
      joint.getWorldPosition(jointPos);
      toEff.subVectors(effPos, jointPos).normalize();
      toTarget.subVectors(targetWorld, jointPos).normalize();
      if (toEff.lengthSq() < 1e-6 || toTarget.lengthSq() < 1e-6) {
        continue;
      }
      deltaWorld.setFromUnitVectors(toEff, toTarget);
      if (joint.parent !== null) {
        joint.parent.getWorldQuaternion(invParentQuat).invert();
        const worldQ = new THREE.Quaternion();
        joint.getWorldQuaternion(worldQ);
        worldQ.premultiply(deltaWorld);
        joint.quaternion.copy(invParentQuat).multiply(worldQ);
      } else {
        joint.quaternion.premultiply(deltaWorld);
      }
      joint.updateMatrixWorld(true);
    }
  }
}

export type IkLimb = "leftHand" | "rightHand" | "leftFoot" | "rightFoot";

export interface PoseViewportController {
  rig: MannequinRig;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  applyPose: (doc: PoseDocument) => void;
  setCamera: (cam: PoseCamera) => void;
  readPose: () => PoseDocument;
  selectBone: (bone: BoneName | null) => void;
  setMode: (mode: "fk" | "ik", limb?: IkLimb) => void;
  setCustomModel: (url: string, format: "glb" | "fbx" | "vrm") => Promise<void>;
  clearCustomModel: () => void;
  resize: (width: number, height: number) => void;
  dispose: () => void;
}

/** Creates an interactive Three.js 3D pose viewport on `canvas`. */
export function createPoseViewport(
  canvas: HTMLCanvasElement,
  initialPose: PoseDocument,
  callbacks: {
    onChange?: (doc: PoseDocument) => void;
    onSelectBone?: (bone: BoneName | null) => void;
  } = {},
): PoseViewportController {
  const renderer = new THREE.WebGLRenderer({
    canvas,
    antialias: true,
    preserveDrawingBuffer: true,
  });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  renderer.setSize(
    canvas.clientWidth || 640,
    canvas.clientHeight || 480,
    false,
  );
  renderer.setClearColor(0x161a1e, 1);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(
    initialPose.camera.fov,
    (canvas.clientWidth || 640) / Math.max(1, canvas.clientHeight || 480),
    0.05,
    50,
  );
  camera.position.set(...initialPose.camera.position);

  const hemi = new THREE.HemisphereLight(0xffffff, 0x3a4048, 0.9);
  scene.add(hemi);
  const dir = new THREE.DirectionalLight(0xffffff, 1.1);
  dir.position.set(2.5, 4.0, 3.0);
  scene.add(dir);

  const grid = new THREE.GridHelper(4, 16, 0x3c4650, 0x252c33);
  scene.add(grid);

  const rig = createMannequinRig();
  scene.add(rig.root);
  applyPoseToRig(rig, initialPose);

  const orbit = new OrbitControls(camera, canvas);
  orbit.enableDamping = true;
  orbit.target.set(...initialPose.camera.target);
  orbit.update();

  const transform = new TransformControls(camera, canvas);
  transform.setMode("rotate");
  transform.setSize(0.75);
  scene.add(transform.getHelper());

  const ikHandle = new THREE.Object3D();
  scene.add(ikHandle);

  let mode: "fk" | "ik" = "fk";
  let activeIkLimb: IkLimb = "rightHand";
  let selectedBone: BoneName | null = null;

  const ikChains = (
    limb: IkLimb,
  ): { chain: THREE.Object3D[]; effector: THREE.Object3D } => {
    switch (limb) {
      case "leftHand":
        return {
          chain: [rig.bones.leftUpperArm, rig.bones.leftLowerArm],
          effector: rig.bones.leftHand,
        };
      case "rightHand":
        return {
          chain: [rig.bones.rightUpperArm, rig.bones.rightLowerArm],
          effector: rig.bones.rightHand,
        };
      case "leftFoot":
        return {
          chain: [rig.bones.leftUpperLeg, rig.bones.leftLowerLeg],
          effector: rig.bones.leftFoot,
        };
      case "rightFoot":
        return {
          chain: [rig.bones.rightUpperLeg, rig.bones.rightLowerLeg],
          effector: rig.bones.rightFoot,
        };
    }
  };

  transform.addEventListener("dragging-changed", (event) => {
    orbit.enabled = !event.value;
    if (!event.value) {
      callbacks.onChange?.(readPoseFromRig(rig, camera, orbit.target));
    }
  });

  transform.addEventListener("objectChange", () => {
    if (mode === "ik") {
      const { chain, effector } = ikChains(activeIkLimb);
      solveCcdIk(chain, effector, ikHandle.position);
    }
  });

  orbit.addEventListener("end", () => {
    callbacks.onChange?.(readPoseFromRig(rig, camera, orbit.target));
  });

  const raycaster = new THREE.Raycaster();
  const pointer = new THREE.Vector2();
  const jointMeshes = Array.from(rig.jointMarkers.keys());

  const onPointerDown = (event: PointerEvent) => {
    if (mode !== "fk" || event.button !== 0) {
      return;
    }
    const rect = canvas.getBoundingClientRect();
    pointer.x = ((event.clientX - rect.left) / rect.width) * 2 - 1;
    pointer.y = -((event.clientY - rect.top) / rect.height) * 2 + 1;
    raycaster.setFromCamera(pointer, camera);
    const hits = raycaster.intersectObjects(jointMeshes, false);
    if (hits.length > 0) {
      const hitMesh = hits[0].object as THREE.Mesh;
      const bone = rig.jointMarkers.get(hitMesh) ?? null;
      selectBone(bone);
    }
  };
  canvas.addEventListener("pointerdown", onPointerDown);

  function selectBone(bone: BoneName | null) {
    selectedBone = bone;
    for (const [mesh, name] of rig.jointMarkers.entries()) {
      const mat = mesh.material as THREE.MeshStandardMaterial;
      mat.color.setHex(name === bone ? 0xf5c542 : 0x2fb59b);
    }
    if (mode === "fk") {
      if (bone !== null) {
        transform.setMode("rotate");
        transform.attach(rig.bones[bone]);
      } else {
        transform.detach();
      }
    }
    callbacks.onSelectBone?.(bone);
  }

  function setMode(next: "fk" | "ik", limb?: IkLimb) {
    mode = next;
    if (limb !== undefined) {
      activeIkLimb = limb;
    }
    if (mode === "ik") {
      const { effector } = ikChains(activeIkLimb);
      effector.getWorldPosition(ikHandle.position);
      transform.setMode("translate");
      transform.attach(ikHandle);
    } else {
      transform.setMode("rotate");
      if (selectedBone !== null) {
        transform.attach(rig.bones[selectedBone]);
      } else {
        transform.detach();
      }
    }
  }

  let customRoot: THREE.Object3D | null = null;
  let customBones: Partial<Record<BoneName, THREE.Object3D>> = {};

  function syncCustomBones() {
    if (customRoot === null) {
      return;
    }
    for (const name of BONE_NAMES) {
      const target = customBones[name];
      if (target !== undefined) {
        target.quaternion.copy(rig.bones[name].quaternion);
      }
    }
  }

  function clearCustomModel() {
    if (customRoot !== null) {
      scene.remove(customRoot);
      customRoot = null;
      customBones = {};
    }
    for (const mesh of rig.meshes) {
      mesh.visible = true;
    }
  }

  async function setCustomModel(url: string, format: "glb" | "fbx" | "vrm") {
    clearCustomModel();
    let root: THREE.Object3D;
    const boneMap: Partial<Record<BoneName, THREE.Object3D>> = {};
    if (format === "fbx") {
      const { FBXLoader } =
        await import("three/examples/jsm/loaders/FBXLoader.js");
      const loader = new FBXLoader();
      root = await loader.loadAsync(url);
    } else {
      const { GLTFLoader } =
        await import("three/examples/jsm/loaders/GLTFLoader.js");
      const loader = new GLTFLoader();
      if (format === "vrm") {
        const { VRMLoaderPlugin } = await import("@pixiv/three-vrm");
        loader.register((parser) => new VRMLoaderPlugin(parser));
      }
      const gltf = await loader.loadAsync(url);
      const vrm = (
        gltf.userData as {
          vrm?: {
            scene: THREE.Object3D;
            humanoid?: {
              getNormalizedBoneNode: (name: string) => THREE.Object3D | null;
            };
          };
        }
      )?.vrm;
      root = vrm?.scene ?? gltf.scene;
      if (vrm?.humanoid !== undefined) {
        for (const name of BONE_NAMES) {
          const node = vrm.humanoid.getNormalizedBoneNode(name);
          if (node !== null) {
            boneMap[name] = node;
          }
        }
      }
    }
    root.traverse((obj) => {
      if (obj.name) {
        const mapped = mapBoneName(obj.name);
        if (mapped !== null && boneMap[mapped] === undefined) {
          boneMap[mapped] = obj;
        }
      }
    });
    customRoot = root;
    customBones = boneMap;
    scene.add(root);
    for (const mesh of rig.meshes) {
      mesh.visible = false;
    }
    syncCustomBones();
  }

  let raf = 0;
  const tick = () => {
    raf = requestAnimationFrame(tick);
    syncCustomBones();
    orbit.update();
    renderer.render(scene, camera);
  };
  tick();

  return {
    rig,
    scene,
    camera,
    applyPose(doc: PoseDocument) {
      applyPoseToRig(rig, doc);
      syncCustomBones();
      if (mode === "ik") {
        ikChains(activeIkLimb).effector.getWorldPosition(ikHandle.position);
      }
    },
    setCamera(cam: PoseCamera) {
      camera.fov = cam.fov;
      camera.position.set(...cam.position);
      camera.updateProjectionMatrix();
      orbit.target.set(...cam.target);
      orbit.update();
    },
    readPose() {
      return readPoseFromRig(rig, camera, orbit.target);
    },
    selectBone,
    setMode,
    setCustomModel,
    clearCustomModel,
    resize(width: number, height: number) {
      camera.aspect = width / Math.max(1, height);
      camera.updateProjectionMatrix();
      renderer.setSize(width, height, false);
    },
    dispose() {
      cancelAnimationFrame(raf);
      clearCustomModel();
      canvas.removeEventListener("pointerdown", onPointerDown);
      transform.dispose();
      orbit.dispose();
      renderer.dispose();
    },
  };
}
