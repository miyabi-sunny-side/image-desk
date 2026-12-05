import { describe, expect, it } from "vitest";

import { buildBoneMap, mapBoneName } from "./boneMap";

describe("boneMap", () => {
  it("maps Mixamo / Make-It-Animatable bone names", () => {
    expect(mapBoneName("mixamorigHips")).toBe("hips");
    expect(mapBoneName("mixamorig:Spine1")).toBe("spine");
    expect(mapBoneName("mixamorig:Spine2")).toBe("chest");
    expect(mapBoneName("mixamorigLeftArm")).toBe("leftUpperArm");
    expect(mapBoneName("mixamorig:LeftForeArm")).toBe("leftLowerArm");
    expect(mapBoneName("mixamorigRightHand")).toBe("rightHand");
    expect(mapBoneName("mixamorigLeftUpLeg")).toBe("leftUpperLeg");
    expect(mapBoneName("mixamorigLeftLeg")).toBe("leftLowerLeg");
    expect(mapBoneName("mixamorigRightFoot")).toBe("rightFoot");
  });

  it("maps UniRig / Blender / SMPL bone names", () => {
    expect(mapBoneName("pelvis")).toBe("hips");
    expect(mapBoneName("unirig_chest")).toBe("chest");
    expect(mapBoneName("DEF-upper_arm.L")).toBe("leftUpperArm");
    expect(mapBoneName("DEF-forearm.R")).toBe("rightLowerArm");
    expect(mapBoneName("L_Thigh")).toBe("leftUpperLeg");
    expect(mapBoneName("R_Knee")).toBe("rightLowerLeg");
    expect(mapBoneName("left_ankle")).toBe("leftFoot");
  });

  it("maps VRM Humanoid, UniVRM J_Bip, and SMPL/Biped bone names consistently", () => {
    expect(mapBoneName("leftUpperArm")).toBe("leftUpperArm");
    expect(mapBoneName("rightLowerLeg")).toBe("rightLowerLeg");
    expect(mapBoneName("upperChest")).toBe("chest");
    expect(mapBoneName("Spine3")).toBe("chest");
    expect(mapBoneName("J_Bip_C_Hips")).toBe("hips");
    expect(mapBoneName("J_Bip_L_Shoulder")).toBe("leftShoulder");
    expect(mapBoneName("J_Bip_R_Shoulder")).toBe("rightShoulder");
    expect(mapBoneName("J_Bip_L_UpperArm")).toBe("leftUpperArm");
    expect(mapBoneName("J_Bip_R_Hand")).toBe("rightHand");
    expect(mapBoneName("Bip01_L_Thigh")).toBe("leftUpperLeg");
    expect(mapBoneName("L_Shoulder")).toBe("leftUpperArm");
    expect(mapBoneName("LeftShoulder")).toBe("leftShoulder");
  });

  it("ignores unknown / secondary bones and builds first-match map", () => {
    expect(mapBoneName("Hair_Back_01")).toBeNull();
    expect(mapBoneName("Skirt_L_02")).toBeNull();
    expect(mapBoneName("")).toBeNull();

    const result = buildBoneMap([
      "mixamorigHips",
      "pelvis",
      "mixamorig:Head",
      "Hair_01",
    ]);
    expect(result).toEqual({
      hips: "mixamorigHips",
      head: "mixamorig:Head",
    });
  });
});
