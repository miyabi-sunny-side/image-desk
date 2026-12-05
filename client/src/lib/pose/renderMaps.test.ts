import * as THREE from "three";
import { describe, expect, it } from "vitest";

import {
  computeOpenPoseDrawData,
  makeDepthMaterial,
  makeNormalMaterial,
} from "./renderMaps";
import {
  applyPoseToRig,
  createMannequinRig,
  disposeObject3D,
} from "./skeleton";
import { createDefaultPose } from "./schema";

describe("pose/renderMaps", () => {
  it("includes Three.js skinning and morph chunks in Depth and Normal override shaders", () => {
    const depthMat = makeDepthMaterial(1.0, 5.0);
    const normalMat = makeNormalMaterial();

    expect(depthMat.vertexShader).toContain("#include <skinning_pars_vertex>");
    expect(depthMat.vertexShader).toContain("#include <skinbase_vertex>");
    expect(depthMat.vertexShader).toContain("#include <skinning_vertex>");
    expect(depthMat.side).toBe(THREE.DoubleSide);

    expect(normalMat.vertexShader).toContain("#include <skinning_pars_vertex>");
    expect(normalMat.vertexShader).toContain("#include <skinbase_vertex>");
    expect(normalMat.vertexShader).toContain("#include <skinnormal_vertex>");
    expect(normalMat.vertexShader).toContain("#include <skinning_vertex>");
    expect(normalMat.side).toBe(THREE.DoubleSide);

    depthMat.dispose();
    normalMat.dispose();
  });

  it("omits nose and all face keypoints when includeFace is false", () => {
    const rig = createMannequinRig();
    applyPoseToRig(rig, createDefaultPose("standing"));
    const cam = new THREE.PerspectiveCamera(40, 832 / 1216, 0.05, 50);
    cam.position.set(0, 1.15, 2.8);
    cam.lookAt(0, 0.95, 0);
    cam.updateMatrixWorld(true);

    const noFace = computeOpenPoseDrawData(rig, cam, 832, 1216, {
      includeFace: false,
      includeHands: false,
    });
    expect(noFace.keypoints[0]).toBeNull(); // Nose
    expect(noFace.keypoints[14]).toBeNull(); // REye
    expect(noFace.keypoints[15]).toBeNull(); // LEye
    expect(noFace.keypoints[16]).toBeNull(); // REar
    expect(noFace.keypoints[17]).toBeNull(); // LEar
    // Body joints remain present
    expect(noFace.keypoints[1]).not.toBeNull(); // Neck
    expect(noFace.limbs.length).toBe(12); // Only 12 body limbs, no neck-to-nose or face limbs

    disposeObject3D(rig.root);
  });

  it("hides face keypoints from rear camera views and draws 5-finger OpenPose hands", () => {
    const rig = createMannequinRig();
    applyPoseToRig(rig, createDefaultPose("standing"));

    // Front camera sees full 5-point face and 5-finger hands (2 hands x 5 fingers x 4 segments)
    const frontCam = new THREE.PerspectiveCamera(40, 832 / 1216, 0.05, 50);
    frontCam.position.set(0, 1.15, 2.8);
    frontCam.lookAt(0, 0.95, 0);
    frontCam.updateMatrixWorld(true);

    const front = computeOpenPoseDrawData(rig, frontCam, 832, 1216, {
      includeFace: true,
      includeHands: true,
    });
    expect(front.keypoints[0]).not.toBeNull();
    expect(front.keypoints[14]).not.toBeNull();
    expect(front.keypoints[15]).not.toBeNull();
    expect(front.keypoints[16]).not.toBeNull();
    expect(front.keypoints[17]).not.toBeNull();
    expect(front.handSegments.length).toBe(40);
    expect(front.handPoints.length).toBe(40);
    expect(front.handSegments.every((seg) => seg.color !== "#ffffff")).toBe(
      true,
    );

    // Rear camera hides all face landmarks so they do not bleed through the back of the head
    const rearCam = new THREE.PerspectiveCamera(40, 832 / 1216, 0.05, 50);
    rearCam.position.set(0, 1.15, -2.8);
    rearCam.lookAt(0, 0.95, 0);
    rearCam.updateMatrixWorld(true);

    const rear = computeOpenPoseDrawData(rig, rearCam, 832, 1216, {
      includeFace: true,
      includeHands: false,
    });
    expect(rear.keypoints[0]).toBeNull();
    expect(rear.keypoints[14]).toBeNull();
    expect(rear.keypoints[15]).toBeNull();
    expect(rear.keypoints[16]).toBeNull();
    expect(rear.keypoints[17]).toBeNull();
    expect(rear.keypoints[1]).not.toBeNull();
    expect(rear.handSegments.length).toBe(0);

    disposeObject3D(rig.root);
  });
});
