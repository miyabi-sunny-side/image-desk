// Pure filename classifier for external pose map imports (Posewright / Poseify PNGs or ZIPs).

export type PoseMapSlot = "openpose" | "depth" | "normal" | "preview";

/** Classifies a filename into its ControlNet map role (`openpose` / `depth` / `normal` / `preview`). */
export function classifyPoseFilename(filename: string): PoseMapSlot {
  const base =
    filename.split(/[/\\]/).pop()?.toLowerCase() ?? filename.toLowerCase();
  if (base.includes("openpose") || base.includes("pose")) {
    return "openpose";
  }
  if (base.includes("depth")) {
    return "depth";
  }
  if (base.includes("normal")) {
    return "normal";
  }
  return "preview";
}

/** Matches a list of filenames to their corresponding map slots (first preview wins). */
export function matchImportedFiles(
  filenames: readonly string[],
): Partial<Record<PoseMapSlot, string>> {
  const matched: Partial<Record<PoseMapSlot, string>> = {};
  for (const name of filenames) {
    const slot = classifyPoseFilename(name);
    if (slot === "preview" && matched.preview !== undefined) {
      continue;
    }
    matched[slot] = name;
  }
  return matched;
}
