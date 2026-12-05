import { describe, expect, it } from "vitest";

import { classifyPoseFilename, matchImportedFiles } from "./importMatch";

describe("pose/importMatch", () => {
  it("classifies openpose, depth, normal, and preview filenames", () => {
    expect(classifyPoseFilename("openpose_01.png")).toBe("openpose");
    expect(classifyPoseFilename("dir/character_pose.PNG")).toBe("openpose");
    expect(classifyPoseFilename("depth_map.png")).toBe("depth");
    expect(classifyPoseFilename("normal_view.webp")).toBe("normal");
    expect(classifyPoseFilename("render_preview.jpg")).toBe("preview");
  });

  it("matches a batch of exported filenames into slots", () => {
    const matched = matchImportedFiles([
      "export/render.png",
      "export/openpose.png",
      "export/depth.png",
      "export/normal.png",
      "export/extra.png",
    ]);
    expect(matched).toEqual({
      preview: "export/render.png",
      openpose: "export/openpose.png",
      depth: "export/depth.png",
      normal: "export/normal.png",
    });
  });
});
