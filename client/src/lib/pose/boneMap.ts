// Pure bone name normalization mapping UniRig, Make-It-Animatable (Mixamo), VRM Humanoid,
// and standard skeleton bone names into PoseEditor's 19 standard humanoid `BoneName` IDs.
import type { BoneName } from "./schema";

const EXACT_MAP: Record<string, BoneName> = {
  // Standard / VRM Humanoid (lowercased, kept in lockstep with src/poses.rs::map_bone_name)
  hips: "hips",
  pelvis: "hips",
  root: "hips",

  spine: "spine",
  spine1: "spine",
  torso: "spine",

  chest: "chest",
  chest1: "chest",
  spine2: "chest",
  spine3: "chest",
  upperchest: "chest",

  neck: "neck",
  head: "head",

  leftshoulder: "leftShoulder",
  leftcollar: "leftShoulder",
  lcollar: "leftShoulder",
  lclavicle: "leftShoulder",
  claviclel: "leftShoulder",
  shoulderl: "leftShoulder",
  collarl: "leftShoulder",

  leftupperarm: "leftUpperArm",
  upperarml: "leftUpperArm",
  lupperarm: "leftUpperArm",
  leftarm: "leftUpperArm",
  larm: "leftUpperArm",
  arml: "leftUpperArm",
  lshoulder: "leftUpperArm",

  leftlowerarm: "leftLowerArm",
  lowerarml: "leftLowerArm",
  llowerarm: "leftLowerArm",
  leftforearm: "leftLowerArm",
  forearml: "leftLowerArm",
  lforearm: "leftLowerArm",
  leftelbow: "leftLowerArm",
  lelbow: "leftLowerArm",
  elbowl: "leftLowerArm",

  lefthand: "leftHand",
  handl: "leftHand",
  lhand: "leftHand",
  leftwrist: "leftHand",
  lwrist: "leftHand",
  wristl: "leftHand",

  rightshoulder: "rightShoulder",
  rightcollar: "rightShoulder",
  rcollar: "rightShoulder",
  rclavicle: "rightShoulder",
  clavicler: "rightShoulder",
  shoulderr: "rightShoulder",
  collarr: "rightShoulder",

  rightupperarm: "rightUpperArm",
  upperarmr: "rightUpperArm",
  rupperarm: "rightUpperArm",
  rightarm: "rightUpperArm",
  rarm: "rightUpperArm",
  armr: "rightUpperArm",
  rshoulder: "rightUpperArm",

  rightlowerarm: "rightLowerArm",
  lowerarmr: "rightLowerArm",
  rlowerarm: "rightLowerArm",
  rightforearm: "rightLowerArm",
  forearmr: "rightLowerArm",
  rforearm: "rightLowerArm",
  rightelbow: "rightLowerArm",
  relbow: "rightLowerArm",
  elbowr: "rightLowerArm",

  righthand: "rightHand",
  handr: "rightHand",
  rhand: "rightHand",
  rightwrist: "rightHand",
  rwrist: "rightHand",
  wristr: "rightHand",

  leftupperleg: "leftUpperLeg",
  upperlegl: "leftUpperLeg",
  lupperleg: "leftUpperLeg",
  leftupleg: "leftUpperLeg",
  uplegl: "leftUpperLeg",
  lupleg: "leftUpperLeg",
  leftthigh: "leftUpperLeg",
  thighl: "leftUpperLeg",
  lthigh: "leftUpperLeg",
  lefthip: "leftUpperLeg",
  lhip: "leftUpperLeg",
  hipl: "leftUpperLeg",

  leftlowerleg: "leftLowerLeg",
  lowerlegl: "leftLowerLeg",
  llowerleg: "leftLowerLeg",
  leftleg: "leftLowerLeg",
  legl: "leftLowerLeg",
  lleg: "leftLowerLeg",
  leftshin: "leftLowerLeg",
  shinl: "leftLowerLeg",
  lshin: "leftLowerLeg",
  leftcalf: "leftLowerLeg",
  calfl: "leftLowerLeg",
  lcalf: "leftLowerLeg",
  leftknee: "leftLowerLeg",
  lknee: "leftLowerLeg",
  kneel: "leftLowerLeg",

  leftfoot: "leftFoot",
  footl: "leftFoot",
  lfoot: "leftFoot",
  leftankle: "leftFoot",
  lankle: "leftFoot",
  anklel: "leftFoot",

  rightupperleg: "rightUpperLeg",
  upperlegr: "rightUpperLeg",
  rupperleg: "rightUpperLeg",
  rightupleg: "rightUpperLeg",
  uplegr: "rightUpperLeg",
  rupleg: "rightUpperLeg",
  rightthigh: "rightUpperLeg",
  thighr: "rightUpperLeg",
  rthigh: "rightUpperLeg",
  righthip: "rightUpperLeg",
  rhip: "rightUpperLeg",
  hipr: "rightUpperLeg",

  rightlowerleg: "rightLowerLeg",
  lowerlegr: "rightLowerLeg",
  rlowerleg: "rightLowerLeg",
  rightleg: "rightLowerLeg",
  legr: "rightLowerLeg",
  rleg: "rightLowerLeg",
  rightshin: "rightLowerLeg",
  shinr: "rightLowerLeg",
  rshin: "rightLowerLeg",
  rightcalf: "rightLowerLeg",
  calfr: "rightLowerLeg",
  rcalf: "rightLowerLeg",
  rightknee: "rightLowerLeg",
  rknee: "rightLowerLeg",
  kneer: "rightLowerLeg",

  rightfoot: "rightFoot",
  footr: "rightFoot",
  rfoot: "rightFoot",
  rightankle: "rightFoot",
  rankle: "rightFoot",
  ankler: "rightFoot",
};

/** Normalizes a raw bone name (from UniRig, Mixamo/Make-It-Animatable, VRM, or Blender)
 * into a standard `BoneName`, or `null` if unrecognized (e.g. hair/skirt/finger bones). */
export function mapBoneName(raw: string): BoneName | null {
  let key = raw.trim().toLowerCase();
  if (key === "") {
    return null;
  }
  // Strip common rig namespace prefixes (`mixamorig:`, `mixamorig_`, `mixamorig`, `bip01_`, `j_bip_c_`, `def-`, `bone_`)
  key = key
    .replace(/^mixamorig[:_\d]*/i, "")
    .replace(/^bip0*\d+[:_\s-]*/i, "")
    .replace(/^j_bip_[clr]_/, (m) => {
      if (m.endsWith("_l_")) return "left_";
      if (m.endsWith("_r_")) return "right_";
      return "";
    })
    .replace(/^(def|org|mch|bone|joint|unirig)[:_.-]+/i, "");

  // Normalize separators away for lookup
  const compact = key.replace(/[^a-z0-9]/g, "");
  return EXACT_MAP[compact] ?? null;
}

/** Builds a mapping from standard `BoneName` to the first matching source bone name in `names`. */
export function buildBoneMap(
  names: readonly string[],
): Partial<Record<BoneName, string>> {
  const mapped: Partial<Record<BoneName, string>> = {};
  for (const name of names) {
    const std = mapBoneName(name);
    if (std !== null && mapped[std] === undefined) {
      mapped[std] = name;
    }
  }
  return mapped;
}
