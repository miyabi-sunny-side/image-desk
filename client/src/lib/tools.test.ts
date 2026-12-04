import { describe, expect, it } from "vitest";

import type { Tool } from "./api";
import { toolFor, unusable, untilText } from "./tools";

const tool = (more: Partial<Tool>): Tool => ({
  id: "sample-sr",
  kind: "kandinsky-imagesr",
  does: "upscale",
  name: "Sample SR",
  available: true,
  missing: [],
  nodes: true,
  ...more,
});

describe("the tools", () => {
  it("are the first that does the work and can be run, else the first that does it", () => {
    const off = tool({ id: "off", available: false, nodes: false });
    const on = tool({ id: "on" });
    const cut = tool({ id: "cut", does: "cutout" });
    expect(toolFor([off, on, cut], "upscale")?.id).toBe("on");
    expect(toolFor([off, cut], "upscale")?.id).toBe("off");
    expect(toolFor([on], "cutout")).toBeNull();
  });

  it("tell why one cannot be run: its nodes, its files", () => {
    expect(unusable(tool({}))).toBeNull();
    expect(unusable(tool({ available: false, nodes: false }))).toBe(
      "ComfyUIにノードがありません",
    );
    expect(
      unusable(
        tool({
          available: false,
          missing: ["ben3/ben3.pth", "vae/ae.safetensors"],
        }),
      ),
    ).toBe("ファイルが足りません: ben3/ben3.pth、vae/ae.safetensors");
    expect(
      unusable(
        tool({ available: false, nodes: false, missing: ["ben3/ben3.pth"] }),
      ),
    ).toBe("ComfyUIにノードがありません。ファイルが足りません: ben3/ben3.pth");
    expect(unusable(null)).toBe("道具がありません");
  });
});

describe("how long the queue is held", () => {
  it("tells until when, or that it is until it is lifted", () => {
    const now = new Date(2026, 11, 4, 17, 0, 0).getTime();
    const at = (hours: number, minutes: number) =>
      new Date(2026, 11, 4, hours, minutes, 0).getTime() / 1000;
    expect(untilText(null, now)).toBe("解除するまで");
    expect(untilText(at(17, 30), now)).toBe("17:30まで（あと30分）");
    expect(untilText(at(17, 0) + 20, now)).toBe("17:00まで（あと1分）");
    expect(untilText(at(19, 5), now)).toBe("19:05まで（あと2時間5分）");
  });
});
