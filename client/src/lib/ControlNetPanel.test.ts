import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import type {
  ControlImage,
  ControlNetModel,
  ControlNetSlot,
  ControlNetType,
  Recipe,
} from "./api";
import ControlNetPanel, {
  END_PERCENT_PRESETS,
  END_PERCENT_REC_MAX,
  END_PERCENT_REC_MIN,
  controlAspectMismatch,
  pickNextControlNet,
  strengthGuide,
} from "./ControlNetPanel.svelte";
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

  it("shows leftover slots for deletion/clearing and keeps pose picker button when no ControlNet is installed", async () => {
    const onpickpose = vi.fn();
    const leftover: ControlNetSlot[] = [
      {
        controlnet: "missing-pose",
        mode: "openpose",
        image_id: 5,
        strength: 0.9,
        start_percent: 0.0,
        end_percent: 0.8,
      },
      {
        controlnet: "unknown-old-cn",
        mode: "depth",
        image_id: 6,
        strength: 0.65,
        start_percent: 0.0,
        end_percent: 0.8,
      },
    ];
    const { container } = render(ControlNetPanel, {
      slots: leftover,
      available: [CONTROLNETS[2]],
      onpickpose,
    });

    expect(screen.getByText(/ControlNet 未導入/)).toBeTruthy();
    expect(container.querySelectorAll("[data-cn-slot]").length).toBe(2);
    expect(screen.queryByRole("button", { name: /スロットを追加/ })).toBeNull();

    // Pose picker button remains available even when no ControlNet is installed.
    const poseBtn = screen.getByRole("button", {
      name: "保存済みポーズから選ぶ",
    });
    await fireEvent.click(poseBtn);
    expect(onpickpose).toHaveBeenCalledTimes(1);

    // Individual delete removes one leftover slot.
    await fireEvent.click(screen.getAllByRole("button", { name: "削除" })[0]);
    expect(container.querySelectorAll("[data-cn-slot]").length).toBe(1);

    // Clear all removes remaining leftover slots.
    await fireEvent.click(screen.getByRole("button", { name: "すべて解除" }));
    expect(container.querySelectorAll("[data-cn-slot]").length).toBe(0);
  });

  it("ensures no preset value ever contradicts its recommended range across all 7 modes", async () => {
    const modes: ControlNetType[] = [
      "openpose",
      "depth",
      "normal",
      "canny",
      "lineart",
      "tile",
      "softedge",
    ];
    for (const mode of modes) {
      const guide = strengthGuide(mode);
      for (const preset of guide.presets) {
        expect(
          preset.value,
          `${mode} preset ${preset.label} >= recMin`,
        ).toBeGreaterThanOrEqual(guide.recMin);
        expect(
          preset.value,
          `${mode} preset ${preset.label} <= recMax`,
        ).toBeLessThanOrEqual(guide.recMax);
      }
    }
    for (const preset of END_PERCENT_PRESETS) {
      expect(preset.value).toBeGreaterThanOrEqual(END_PERCENT_REC_MIN);
      expect(preset.value).toBeLessThanOrEqual(END_PERCENT_REC_MAX);
    }

    // Verify in DOM that clicking every preset on depth and end_percent never triggers 推奨外.
    const { container } = render(ControlNetPanel, {
      slots: [
        {
          controlnet: "sdxl-union",
          mode: "depth",
          image_id: 1,
          strength: 0.65,
          start_percent: 0.0,
          end_percent: 0.8,
        },
      ],
      available: CONTROLNETS,
      prefix: "preset-cn",
    });
    for (const label of ["弱め", "強め", "序盤のみ", "最後まで"]) {
      await fireEvent.click(screen.getByRole("button", { name: label }));
      expect(container.querySelector('[data-warn="true"]')).toBeNull();
    }
  });

  it("auto-selects slot 2 to the second single-purpose model when two single models are installed", async () => {
    const twoSingles: ControlNetModel[] = [
      {
        id: "noobai-openpose",
        family: "sdxl",
        name: "NoobAI OpenPose",
        kind: "single",
        types: ["openpose"],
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
    ];
    expect(pickNextControlNet(twoSingles, [])).toEqual({
      controlnet: "noobai-openpose",
      mode: "openpose",
    });
    expect(
      pickNextControlNet(twoSingles, [
        {
          controlnet: "noobai-openpose",
          mode: "openpose",
          image_id: 1,
          strength: 0.9,
          start_percent: 0.0,
          end_percent: 0.8,
        },
      ]),
    ).toEqual({
      controlnet: "noobai-depth",
      mode: "depth",
    });

    render(ControlNetPanel, {
      slots: [],
      available: twoSingles,
      prefix: "single-cn",
    });
    const addBtn = screen.getByRole("button", { name: /スロットを追加/ });
    await fireEvent.click(addBtn);
    await fireEvent.click(addBtn);
    expect(
      (document.getElementById("single-cn-model-0") as HTMLSelectElement).value,
    ).toBe("noobai-openpose");
    expect(
      (document.getElementById("single-cn-model-1") as HTMLSelectElement).value,
    ).toBe("noobai-depth");
  });

  it("uses stable slot IDs so deleting a slot during an in-flight upload never overwrites another slot", async () => {
    const pending: Array<(img: ControlImage) => void> = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(
        () =>
          new Promise<Response>((resolve) => {
            pending.push((img) =>
              resolve(
                new Response(JSON.stringify(img), {
                  status: 201,
                  headers: { "content-type": "application/json" },
                }),
              ),
            );
          }),
      ),
    );
    try {
      const { container } = render(ControlNetPanel, {
        slots: [
          {
            controlnet: "sdxl-union",
            mode: "openpose",
            image_id: 0,
            strength: 0.9,
            start_percent: 0.0,
            end_percent: 0.8,
          },
          {
            controlnet: "sdxl-union",
            mode: "depth",
            image_id: 22,
            strength: 0.65,
            start_percent: 0.0,
            end_percent: 0.8,
          },
        ],
        available: CONTROLNETS,
        prefix: "race-cn",
        targetWidth: 832,
        targetHeight: 1216,
      });

      const fileInputs = () =>
        container.querySelectorAll<HTMLInputElement>('input[type="file"]');
      // Start upload on slot 0 and slot 1 concurrently.
      const file0 = new File([new Uint8Array([1])], "p0.png", {
        type: "image/png",
      });
      const file1 = new File([new Uint8Array([2])], "p1.png", {
        type: "image/png",
      });
      await fireEvent.change(fileInputs()[0], { target: { files: [file0] } });
      await fireEvent.change(fileInputs()[1], { target: { files: [file1] } });
      expect(pending.length).toBe(2);

      // Delete slot 0 while both uploads are in flight.
      await fireEvent.click(screen.getAllByRole("button", { name: "削除" })[0]);
      expect(container.querySelectorAll("[data-cn-slot]").length).toBe(1);

      // Resolve deleted slot 0's upload first -> surviving slot must keep image_id=22!
      pending[0]({
        id: 999,
        width: 1024,
        height: 1024,
        url: "/api/control-images/999",
      });
      await Promise.resolve();
      await Promise.resolve();
      expect(
        container
          .querySelector<HTMLImageElement>(".cn-preview")
          ?.getAttribute("src"),
      ).toBe("/api/control-images/22");

      // Resolve surviving slot's upload with a 16:9 image against 832x1216 target ->
      // updates the shifted slot AND triggers aspect ratio mismatch warning!
      pending[1]({
        id: 77,
        width: 1344,
        height: 768,
        url: "/api/control-images/77",
      });
      await waitFor(() =>
        expect(
          container
            .querySelector<HTMLImageElement>(".cn-preview")
            ?.getAttribute("src"),
        ).toBe("/api/control-images/77"),
      );
      expect(container.querySelector("[data-cn-aspect-warn]")).toBeTruthy();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("warns explicitly when a ControlNet slot has no image selected and checks aspect mismatch", () => {
    expect(controlAspectMismatch(1024, 1024, 1024, 1024)).toBe(false);
    expect(controlAspectMismatch(1344, 768, 832, 1216)).toBe(true);

    const { container } = render(ControlNetPanel, {
      slots: [
        {
          controlnet: "sdxl-union",
          mode: "openpose",
          image_id: 0,
          strength: 0.9,
          start_percent: 0.0,
          end_percent: 0.8,
        },
      ],
      available: CONTROLNETS,
    });
    expect(container.querySelector("[data-cn-missing-image]")).toBeTruthy();

    const draft = {
      ...emptyDraft(),
      model: "xl-one",
      positive: "1girl",
      width: 1024,
      height: 1024,
      controlnets: [
        {
          controlnet: "sdxl-union",
          mode: "openpose" as const,
          image_id: 0,
          strength: 0.9,
          start_percent: 0.0,
          end_percent: 0.8,
        },
      ],
    };
    const sdxlChecked = check(draft, "xl-one", "sdxl");
    expect("errors" in sdxlChecked && sdxlChecked.errors.controlnets).toMatch(
      /制御画像が未選択/,
    );
    // Non-SDXL model ignores leftover SDXL ControlNet slots instead of blocking.
    const animaChecked = check(draft, "anima-one", "anima");
    expect("asked" in animaChecked).toBe(true);
    if ("asked" in animaChecked) {
      expect(animaChecked.asked.controlnets).toBeUndefined();
    }
  });
});
