import { cleanup, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Recipe } from "./api";
import { loadModels } from "./models.svelte";
import RecipeList from "./RecipeList.svelte";

const BASE_SETTINGS = {
  width: 832,
  height: 1216,
  steps: 28,
  cfg: 5,
  sampler: "euler",
  scheduler: "normal",
};

describe("RecipeList", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("labels SDXL img2img (masked=false) as 差分/プロンプト and displays ControlNet usage details", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(
        async () =>
          new Response(
            JSON.stringify({
              comfyui_error: null,
              models: [],
              controlnets: [
                {
                  id: "sdxl-union",
                  family: "sdxl",
                  name: "SDXL Union ProMax",
                  kind: "union",
                  types: ["openpose", "depth"],
                  available: true,
                  missing: [],
                },
              ],
            }),
            { status: 200, headers: { "content-type": "application/json" } },
          ),
      ),
    );
    await loadModels();

    const recipe: Recipe = {
      model: "tall-xl",
      family: "sdxl",
      positive: "1girl, smile, seaside",
      negative: "blurry",
      settings: BASE_SETTINGS,
      gacha: null,
      inputs: [12],
      strength: 0.6,
      masked: false,
      controlnets: [
        {
          controlnet: "sdxl-union",
          mode: "openpose",
          image_id: 5,
          strength: 0.9,
          start_percent: 0.0,
          end_percent: 0.8,
        },
      ],
    };

    const { container } = render(RecipeList, { recipe, seed: 42 });
    const text = container.textContent ?? "";
    expect(text).toContain("差分 (img2img)");
    expect(text).toContain("変化の強さ 0.6");
    expect(text).toContain("プロンプト");
    expect(text).not.toContain("描き直し");
    expect(text).not.toContain("指示");
    expect(text).toContain("ControlNet");
    expect(text).toContain("SDXL Union ProMax");
    expect(text).toContain("OpenPose");
    expect(text).toContain("強度 0.9");
    expect(
      container
        .querySelector<HTMLImageElement>(".cn-thumb")
        ?.getAttribute("src"),
    ).toBe("/api/control-images/5");
  });

  it("keeps 描き直し label for masked inpaint recipes", () => {
    const recipe: Recipe = {
      model: "tall-xl",
      family: "sdxl",
      positive: "a blue hat",
      negative: "",
      settings: BASE_SETTINGS,
      gacha: null,
      inputs: [12],
      strength: 0.75,
      masked: true,
    };

    render(RecipeList, { recipe, seed: 7 });
    expect(screen.getByText("描き直し")).toBeTruthy();
    expect(screen.getByText("強さ 0.75")).toBeTruthy();
  });
});
