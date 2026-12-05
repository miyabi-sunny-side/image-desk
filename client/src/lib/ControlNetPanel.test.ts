import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";

import type { ControlNetModel, ControlNetSlot, Recipe } from "./api";
import ControlNetPanel from "./ControlNetPanel.svelte";
import { check, emptyDraft, filled } from "./form";

const CONTROLNETS: ControlNetModel[] = [
  {
    id: "sdxl-union",
    family: "sdxl",
    name: "SDXL Union ProMax",
    kind: "union",
    types: ["openpose", "depth", "normal", "canny"],
    available: true,
    missing: [],
  },
  {
    id: "noobai-depth",
    family: "sdxl",
    name: "NoobAI Depth",
    kind: "single",
    types: ["depth"],
    available: true,
    missing: [],
  },
  {
    id: "missing-pose",
    family: "sdxl",
    name: "Missing Pose",
    kind: "single",
    types: ["openpose"],
    available: false,
    missing: ["controlnet/missing.safetensors"],
  },
];

describe("ControlNetPanel", () => {
  afterEach(() => {
    cleanup();
  });

  it("shows unavailable notice when no ControlNet is installed", () => {
    render(ControlNetPanel, {
      slots: [],
      available: [CONTROLNETS[2]],
    });
    expect(screen.getByText(/ControlNet 未導入/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /スロットを追加/ })).toBeNull();
  });

  it("adds and removes slots up to 4, updates mode presets and recommended range, and highlights out-of-range values", async () => {
    const { container } = render(ControlNetPanel, {
      slots: [],
      available: CONTROLNETS,
      prefix: "test-cn",
    });

    const addBtn = screen.getByRole("button", { name: /スロットを追加/ });
    await fireEvent.click(addBtn);
    expect(container.querySelectorAll("[data-cn-slot]").length).toBe(1);

    // Slot 1 defaults to openpose: initial strength 0.90, recommended 0.70〜1.00
    const strengthSlider = document.getElementById(
      "test-cn-strength-0",
    ) as HTMLInputElement;
    expect(strengthSlider.value).toBe("0.9");
    expect(screen.getByText("推奨: 0.70〜1.00")).toBeTruthy();

    // Switching mode to depth updates initial strength to 0.65 and recommended to 0.50〜0.75
    const modeSelect = document.getElementById(
      "test-cn-mode-0",
    ) as HTMLSelectElement;
    await fireEvent.change(modeSelect, { target: { value: "depth" } });
    expect(strengthSlider.value).toBe("0.65");
    expect(screen.getByText("推奨: 0.50〜0.75")).toBeTruthy();

    // Setting strength outside recommended range (1.20 > 0.75) triggers warning highlight
    await fireEvent.input(strengthSlider, { target: { value: "1.2" } });
    expect(screen.getByText("推奨外")).toBeTruthy();
    expect(container.querySelector('[data-warn="true"]')).toBeTruthy();

    // Add 3 more slots up to max 4, then add button disables
    await fireEvent.click(addBtn);
    await fireEvent.click(addBtn);
    await fireEvent.click(addBtn);
    expect(container.querySelectorAll("[data-cn-slot]").length).toBe(4);
    expect((addBtn as HTMLButtonElement).disabled).toBe(true);

    // Delete one slot -> back to 3 and add button enabled again
    const deleteBtns = screen.getAllByRole("button", { name: "削除" });
    await fireEvent.click(deleteBtns[0]);
    expect(container.querySelectorAll("[data-cn-slot]").length).toBe(3);
    expect((addBtn as HTMLButtonElement).disabled).toBe(false);
  });

  it("restores ControlNet slots from a recipe and passes them in check()", () => {
    const slots: ControlNetSlot[] = [
      {
        controlnet: "sdxl-union",
        mode: "openpose",
        image_id: 11,
        strength: 0.9,
        start_percent: 0.0,
        end_percent: 0.8,
      },
      {
        controlnet: "noobai-depth",
        mode: "depth",
        image_id: 12,
        strength: 0.65,
        start_percent: 0.05,
        end_percent: 0.75,
      },
    ];
    const recipe: Recipe = {
      model: "xl-one",
      family: "sdxl",
      positive: "1girl",
      negative: "",
      settings: {
        width: 1024,
        height: 1024,
        steps: 28,
        cfg: 6,
        sampler: "euler",
        scheduler: "normal",
      },
      gacha: { cut: 0.3 },
      controlnets: slots,
    };
    const draft = filled(emptyDraft(), recipe, 4);
    expect(draft.controlnets).toEqual(slots);

    const checked = check(draft, "xl-one");
    expect("asked" in checked).toBe(true);
    if ("asked" in checked) {
      expect(checked.asked.controlnets).toEqual(slots);
    }
  });
});
