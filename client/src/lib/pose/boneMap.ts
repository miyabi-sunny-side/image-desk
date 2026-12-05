// Pure bone name normalization mapping UniRig, Make-It-Animatable (Mixamo), VRM Humanoid,
// and standard skeleton bone names into PoseEditor's 19 standard humanoid `BoneName` IDs.
import type { BoneName } from "./schema";

const EXACT_MAP: Record<string, BoneName> = {
  // Standard / VRM Humanoid (lowercased)
  hips: "hips",
  spine: "spine",
  chest: "chest",
  upperchest: "chest",
  neck: "neck",
  head: "head",
  leftshoulder: "leftShoulder",
  leftupperarm: "leftUpperArm",
  leftlowerarm: "leftLowerArm",
  lefthand: "leftHand",
  rightshoulder: "rightShoulder",
  rightupperarm: "rightUpperArm",
  rightlowerarm: "rightLowerArm",
  righthand: "rightHand",
  leftupperleg: "leftUpperLeg",
  leftlowerleg: "leftLowerLeg",
  leftfoot: "leftFoot",
  rightupperleg: "rightUpperLeg",
  rightlowerleg: "rightLowerLeg",
  rightfoot: "rightFoot",

  // Mixamo / Make-It-Animatable (with `mixamorig` prefix stripped)
  spine1: "spine",
  spine2: "chest",
  leftarm: "leftUpperArm",
  leftforearm: "leftLowerArm",
  rightarm: "rightUpperArm",
  rightforearm: "rightLowerArm",
  leftupleg: "leftUpperLeg",
  leftleg: "leftLowerLeg",
  rightupleg: "rightUpperLeg",
  rightleg: "rightLowerLeg",

  // UniRig / SMPL / Blender Rigify common names
  pelvis: "hips",
  root: "hips",
  jbiplchhips: "hips",
  torso: "spine",
  chest1: "chest",
  claviclel: "leftShoulder",
  lclavicle: "leftShoulder",
  lcollar: "leftShoulder",
  leftcollar: "leftShoulder",
  shoulderl: "leftShoulder",
  upperarml: "leftUpperArm",
  lupperarm: "leftUpperArm",
  larm: "leftUpperArm",
  lshoulder: "leftUpperArm",
  lowerarml: "leftLowerArm",
  forearml: "leftLowerArm",
  llowerarm: "leftLowerArm",
  lforearm: "leftLowerArm",
  lelbow: "leftLowerArm",
  leftelbow: "leftLowerArm",
  handl: "leftHand",
  lhand: "leftHand",
  lwrist: "leftHand",
  leftwrist: "leftHand",
  clavicler: "rightShoulder",
  rclavicle: "rightShoulder",
  rcollar: "rightShoulder",
  rightcollar: "rightShoulder",
  shoulderr: "rightShoulder",
  upperarmr: "rightUpperArm",
  rupperarm: "rightUpperArm",
  rarm: "rightUpperArm",
  rshoulder: "rightUpperArm",
  lowerarmr: "rightLowerArm",
  forearmr: "rightLowerArm",
  rlowerarm: "rightLowerArm",
  rforearm: "rightLowerArm",
  relbow: "rightLowerArm",
  rightelbow: "rightLowerArm",
  handr: "rightHand",
  rhand: "rightHand",
  rwrist: "rightHand",
  rightwrist: "rightHand",
  thighl: "leftUpperLeg",
  lthigh: "leftUpperLeg",
  leftthigh: "leftUpperLeg",
  lhip: "leftUpperLeg",
  lefthip: "leftUpperLeg",
  uplegl: "leftUpperLeg",
  shinl: "leftLowerLeg",
  calfl: "leftLowerLeg",
  lshin: "leftLowerLeg",
  lcalf: "leftLowerLeg",
  lknee: "leftLowerLeg",
  leftknee: "leftLowerLeg",
  legl: "leftLowerLeg",
  footl: "leftFoot",
  lfoot: "leftFoot",
  lankle: "leftFoot",
  leftankle: "leftFoot",
  thighr: "rightUpperLeg",
  rthigh: "rightUpperLeg",
  rightthigh: "rightUpperLeg",
  rhip: "rightUpperLeg",
  righthip: "rightUpperLeg",
  uplegr: "rightUpperLeg",
  shinr: "rightLowerLeg",
  calfr: "rightLowerLeg",
  rshin: "rightLowerLeg",
  rcalf: "rightLowerLeg",
  rknee: "rightLowerLeg",
  rightknee: "rightLowerLeg",
  legr: "rightLowerLeg",
  footr: "rightFoot",
  rfoot: "rightFoot",
  rankle: "rightFoot",
  rightankle: "rightFoot",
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
      if (m.endsWith("_l_")) return "l_";
      if (m.endsWith("_r_")) return "r_";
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
