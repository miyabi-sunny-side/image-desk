import { describe, expect, it } from "vitest";

import { PRESET_MOTIONS, parseBvhText, sampleMotion } from "./motion";
import { validatePoseDocument } from "./schema";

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
});
