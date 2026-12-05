import * as THREE from "three";
import { describe, expect, it, vi } from "vitest";

import {
  applyPoseToRig,
  captureCustomBoneBindings,
  createMannequinRig,
  disposeObject3D,
  normalizeCustomModelScale,
  readPoseFromRig,
  syncCustomModelRig,
} from "./skeleton";
import { createDefaultPose } from "./schema";

describe("pose/skeleton custom 3D model helpers", () => {
  it("preserves rig and model_3d_id metadata in readPoseFromRig", () => {
    const rig = createMannequinRig();
    const camera = new THREE.PerspectiveCamera(40, 4 / 3, 0.05, 50);
    camera.position.set(0, 1.15, 2.8);
    const target = new THREE.Vector3(0, 0.95, 0);

    const doc = readPoseFromRig(rig, camera, target, {
      rig: "vrm",
      model_3d_id: 77,
    });
    expect(doc.actors[0].rig).toBe("vrm");
    expect(doc.actors[0].model_3d_id).toBe(77);

    const defaultDoc = readPoseFromRig(rig, camera, target);
    expect(defaultDoc.actors[0].rig).toBe("mannequin");
    expect(defaultDoc.actors[0].model_3d_id).toBeUndefined();

    disposeObject3D(rig.root);
  });

  it("applies GLB/FBX bind-pose delta rotations and rig.root transform accurately", () => {
    const rig = createMannequinRig();
    applyPoseToRig(rig, createDefaultPose("t-pose"));

    // Build a custom skeleton with non-identity rest bone rolls (as in Mixamo / Blender FBX)
    const wrapper = new THREE.Group();
    const model = new THREE.Group();
    const parentBone = new THREE.Bone();
    parentBone.name = "mixamorig:LeftShoulder";
    parentBone.quaternion.setFromEuler(new THREE.Euler(Math.PI / 2, 0, 0));
    const childBone = new THREE.Bone();
    childBone.name = "mixamorig:LeftArm";
    childBone.quaternion.setFromEuler(new THREE.Euler(0, Math.PI / 4, 0));
    parentBone.add(childBone);
    model.add(parentBone);
    wrapper.add(model);

    const restParentLocal = parentBone.quaternion.clone();
    const restChildLocal = childBone.quaternion.clone();
    wrapper.updateMatrixWorld(true);
    const restChildWorld = childBone.getWorldQuaternion(new THREE.Quaternion());

    const bindings = captureCustomBoneBindings(
      {
        leftShoulder: { node: parentBone, normalized: false },
        leftUpperArm: { node: childBone, normalized: false },
      },
      wrapper,
    );

    // 1. In T-pose (identity rig bones), custom bones keep their exact bind-pose quaternions.
    syncCustomModelRig(rig, wrapper, bindings);
    expect(parentBone.quaternion.angleTo(restParentLocal)).toBeLessThan(1e-5);
    expect(childBone.quaternion.angleTo(restChildLocal)).toBeLessThan(1e-5);

    // 2. Rotating rig.bones.leftUpperArm by -72 deg around character Z rotates childBone by
    //    that exact delta in character space (W' = q_rig * W_rest), and copies rig.root transform.
    const armDelta = new THREE.Quaternion().setFromAxisAngle(
      new THREE.Vector3(0, 0, 1),
      -1.25,
    );
    rig.bones.leftUpperArm.quaternion.copy(armDelta);
    rig.root.position.set(0.15, 0.25, -0.1);
    rig.root.quaternion.setFromAxisAngle(
      new THREE.Vector3(0, 1, 0),
      Math.PI / 3,
    );

    syncCustomModelRig(rig, wrapper, bindings);
    expect(wrapper.position.x).toBeCloseTo(0.15, 5);
    expect(wrapper.position.y).toBeCloseTo(0.25, 5);
    expect(wrapper.position.z).toBeCloseTo(-0.1, 5);
    expect(wrapper.quaternion.angleTo(rig.root.quaternion)).toBeLessThan(1e-5);

    // Inspect character-local orientation by resetting wrapper rotation temporarily
    wrapper.quaternion.identity();
    wrapper.updateMatrixWorld(true);
    const actualChildWorld = childBone.getWorldQuaternion(
      new THREE.Quaternion(),
    );
    const expectedChildWorld = armDelta.clone().multiply(restChildWorld);
    expect(actualChildWorld.angleTo(expectedChildWorld)).toBeLessThan(1e-5);

    disposeObject3D(rig.root);
  });

  it("normalizes centimeter-scale FBX bounding box to meters and grounds on y=0", () => {
    const fbxRoot = new THREE.Group();
    const mesh = new THREE.Mesh(
      new THREE.BoxGeometry(50, 170, 30),
      new THREE.MeshBasicMaterial(),
    );
    mesh.position.set(20, 95, -15);
    fbxRoot.add(mesh);

    normalizeCustomModelScale(fbxRoot, "fbx");
    const box = new THREE.Box3().setFromObject(fbxRoot);
    const size = box.getSize(new THREE.Vector3());
    const center = box.getCenter(new THREE.Vector3());

    expect(size.y).toBeCloseTo(1.7, 4);
    expect(box.min.y).toBeCloseTo(0, 4);
    expect(center.x).toBeCloseTo(0, 4);
    expect(center.z).toBeCloseTo(0, 4);

    disposeObject3D(fbxRoot);
  });

  it("disposes geometries, materials, textures, shader uniform textures, and skeletons", () => {
    const root = new THREE.Group();
    const geo = new THREE.BoxGeometry(1, 1, 1);
    const mapTex = new THREE.DataTexture(new Uint8Array(4), 1, 1);
    const stdMat = new THREE.MeshStandardMaterial({ map: mapTex });
    const uniformTex = new THREE.DataTexture(new Uint8Array(4), 1, 1);
    const shaderMat = new THREE.ShaderMaterial({
      uniforms: { uTex: { value: uniformTex } },
    });
    const mesh = new THREE.Mesh(geo, [stdMat, shaderMat]);
    root.add(mesh);

    const geoSpy = vi.spyOn(geo, "dispose");
    const stdMatSpy = vi.spyOn(stdMat, "dispose");
    const shaderMatSpy = vi.spyOn(shaderMat, "dispose");
    const mapTexSpy = vi.spyOn(mapTex, "dispose");
    const uniformTexSpy = vi.spyOn(uniformTex, "dispose");

    disposeObject3D(root);

    expect(geoSpy).toHaveBeenCalledTimes(1);
    expect(stdMatSpy).toHaveBeenCalledTimes(1);
    expect(shaderMatSpy).toHaveBeenCalledTimes(1);
    expect(mapTexSpy).toHaveBeenCalledTimes(1);
    expect(uniformTexSpy).toHaveBeenCalledTimes(1);
  });
});
