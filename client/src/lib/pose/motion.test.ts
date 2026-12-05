import { describe, expect, it } from "vitest";

import {
  PRESET_MOTIONS,
  extractVrmaClip,
  parseBvhText,
  sampleMotion,
} from "./motion";
import {
  axisAngleToQuat,
  eulerToQuat,
  quatMultiply,
  validatePoseDocument,
} from "./schema";

describe("pose/motion", () => {
  it("provides 10 MIT procedural preset motions and extracts valid static PoseDocuments at any time t", () => {
    expect(PRESET_MOTIONS.length).toBeGreaterThanOrEqual(10);
    const jump = PRESET_MOTIONS.find((m) => m.id === "jump")!;
    expect(jump).toBeTruthy();

    const start = sampleMotion(jump, 0);
    const mid = sampleMotion(jump, 0.25);
    const peak = sampleMotion(jump, 0.5);
    expect(validatePoseDocument(start)).not.toBeNull();
    expect(validatePoseDocument(mid)).not.toBeNull();
    expect(validatePoseDocument(peak)).not.toBeNull();

    // Midpoint root Y lies strictly between crouch (-0.15) and jump peak (0.35)
    expect(mid.actors[0].root.position[1]).toBeCloseTo(0.1, 4);
    expect(peak.actors[0].root.position[1]).toBeCloseTo(0.35, 4);
  });

  it("parses a BVH motion clip and allows frame extraction", () => {
    const sampleBvh = `HIERARCHY
ROOT Hips
{
  OFFSET 0 0 0
  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation
  JOINT Spine
  {
    OFFSET 0 10 0
    CHANNELS 3 Zrotation Xrotation Yrotation
    End Site
    {
      OFFSET 0 10 0
    }
  }
}
MOTION
Frames: 2
Frame Time: 0.5
0 0 0 0 0 0 0 0 0
0 0 0 0 0 90 0 45 0
`;
    const clip = parseBvhText(sampleBvh, "sample.bvh");
    expect(clip.name).toBe("sample.bvh");
    expect(clip.duration).toBeCloseTo(0.5, 5);
    expect(clip.keyframes.length).toBe(2);

    const extracted = sampleMotion(clip, 0.25);
    expect(validatePoseDocument(extracted)).not.toBeNull();
    expect(extracted.actors[0].bones.spine).toHaveLength(4);
  });

  it("honors BVH CHANNELS rotation order, root translation, and unified bone mapping", () => {
    const makeBvh = (order: string) => `HIERARCHY
ROOT mixamorig:Hips
{
  OFFSET 0 0 0
  CHANNELS 6 Xposition Yposition Zposition ${order}
  JOINT mixamorig:Spine1
  {
    OFFSET 0 10 0
    CHANNELS 3 ${order}
    JOINT mixamorig:Spine2
    {
      OFFSET 0 15 0
      CHANNELS 3 ${order}
      End Site
      {
        OFFSET 0 10 0
      }
    }
  }
}
MOTION
Frames: 2
Frame Time: 0.5
0 95 0 0 0 0 0 0 0 0 0 0
20 125 -10 90 90 0 90 90 0 30 0 0
`;
    const zxy = parseBvhText(makeBvh("Zrotation Xrotation Yrotation"));
    const xyz = parseBvhText(makeBvh("Xrotation Yrotation Zrotation"));

    // Unified bone map maps Spine1 -> spine and Spine2 -> chest
    expect(zxy.keyframes[1].bones.spine).toBeDefined();
    expect(zxy.keyframes[1].bones.chest).toBeDefined();

    // Zrotation(90) * Xrotation(90) != Xrotation(90) * Yrotation(90)
    const expectedZxy = quatMultiply(
      axisAngleToQuat([0, 0, 1], Math.PI / 2),
      axisAngleToQuat([1, 0, 0], Math.PI / 2),
    );
    const expectedXyz = quatMultiply(
      axisAngleToQuat([1, 0, 0], Math.PI / 2),
      axisAngleToQuat([0, 1, 0], Math.PI / 2),
    );
    for (let i = 0; i < 4; i++) {
      expect(zxy.keyframes[1].bones.spine[i]).toBeCloseTo(expectedZxy[i], 5);
      expect(xyz.keyframes[1].bones.spine[i]).toBeCloseTo(expectedXyz[i], 5);
    }
    expect(zxy.keyframes[1].bones.spine).not.toEqual(
      xyz.keyframes[1].bones.spine,
    );

    // Centimeter-scale root translation converted to meter deltas from rest height
    expect(zxy.keyframes[0].rootPosition).toEqual([0, 0, 0]);
    expect(zxy.keyframes[1].rootPosition?.[0]).toBeCloseTo(0.2, 5);
    expect(zxy.keyframes[1].rootPosition?.[1]).toBeCloseTo(0.3, 5);
    expect(zxy.keyframes[1].rootPosition?.[2]).toBeCloseTo(-0.1, 5);
  });

  it("extracts VRMA clips with smooth quaternion slerp and hip translation", () => {
    const q0 = eulerToQuat(0, 0, 0);
    const q1 = eulerToQuat(0, Math.PI / 2, 0);
    const clip = extractVrmaClip(
      {
        duration: 1.0,
        restHipsPosition: { x: 0, y: 0.9, z: 0 },
        humanoidTracks: {
          rotation: new Map([
            [
              "hips",
              {
                times: new Float32Array([0, 1.0]),
                values: new Float32Array([...q0, ...q1]),
              },
            ],
            [
              "upperChest",
              {
                times: new Float32Array([0, 1.0]),
                values: new Float32Array([...q0, ...q1]),
              },
            ],
          ]),
          translation: new Map([
            [
              "hips",
              {
                times: new Float32Array([0, 1.0]),
                values: new Float32Array([0, 0.9, 0, 0.4, 1.3, -0.2]),
              },
            ],
          ]),
        },
      },
      "walk.vrma",
    );

    expect(clip.name).toBe("walk.vrma");
    expect(clip.duration).toBeCloseTo(1.0, 5);

    const mid = sampleMotion(clip, 0.5);
    const expectedMidQ = eulerToQuat(0, Math.PI / 4, 0);
    for (let i = 0; i < 4; i++) {
      expect(mid.actors[0].bones.hips[i]).toBeCloseTo(expectedMidQ[i], 4);
      expect(mid.actors[0].bones.chest[i]).toBeCloseTo(expectedMidQ[i], 4);
    }
    expect(mid.actors[0].root.position[0]).toBeCloseTo(0.2, 4);
    expect(mid.actors[0].root.position[1]).toBeCloseTo(0.2, 4);
    expect(mid.actors[0].root.position[2]).toBeCloseTo(-0.1, 4);
  });
});
