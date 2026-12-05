import { describe, expect, it } from "vitest";

import {
  BONE_NAMES,
  cameraDistance,
  createDefaultPose,
  eulerToQuat,
  parsePoseDocument,
  quatSlerp,
  serializePoseDocument,
  setCameraDistance,
  validatePoseDocument,
} from "./schema";

describe("pose/schema", () => {
  it("creates valid default standing and t-pose documents with all humanoid bones", () => {
    const standing = createDefaultPose("standing");
    const tpose = createDefaultPose("t-pose");
    expect(standing.version).toBe(1);
    expect(standing.actors.length).toBe(1);
    for (const bone of BONE_NAMES) {
      expect(standing.actors[0].bones[bone]).toHaveLength(4);
      expect(tpose.actors[0].bones[bone]).toHaveLength(4);
    }
    expect(standing.actors[0].bones.leftUpperArm).not.toEqual(
      tpose.actors[0].bones.leftUpperArm,
    );
  });

  it("round-trips through JSON and rejects malformed pose documents", () => {
    const doc = createDefaultPose("standing");
    const json = serializePoseDocument(doc);
    const parsed = parsePoseDocument(json);
    expect(parsed).toEqual(doc);

    expect(parsePoseDocument("not json")).toBeNull();
    expect(validatePoseDocument({ version: 2 })).toBeNull();
    expect(
      validatePoseDocument({
        version: 1,
        camera: { position: [0, 1, 2], target: [0, 1, 0], fov: 999 },
        actors: doc.actors,
      }),
    ).toBeNull();
    expect(
      validatePoseDocument({
        version: 1,
        camera: doc.camera,
        actors: [],
      }),
    ).toBeNull();
  });

  it("interpolates unit quaternions smoothly via slerp", () => {
    const a = eulerToQuat(0, 0, 0);
    const b = eulerToQuat(0, Math.PI / 2, 0);
    const mid = quatSlerp(a, b, 0.5);
    const expected = eulerToQuat(0, Math.PI / 4, 0);
    for (let i = 0; i < 4; i++) {
      expect(mid[i]).toBeCloseTo(expected[i], 5);
    }
  });

  it("adjusts camera distance radially from target without warping rear viewpoints", () => {
    const rearCam = {
      position: [0, 1.15, -2.8] as [number, number, number],
      target: [0, 0.95, 0] as [number, number, number],
      fov: 40,
    };
    const origDist = cameraDistance(rearCam);
    expect(origDist).toBeCloseTo(Math.hypot(0, 0.2, -2.8), 5);

    const farther = setCameraDistance(rearCam, 4.2);
    expect(cameraDistance(farther)).toBeCloseTo(4.2, 5);
    expect(farther.position[2]).toBeLessThan(-3.5);
    expect(farther.target).toEqual(rearCam.target);
    expect(farther.fov).toBe(40);
  });
});
