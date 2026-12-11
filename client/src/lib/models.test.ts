import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Model } from "./api";
import {
  MODEL_STORAGE_KEY,
  chooseModel,
  groups,
  RECHECK,
  loadModels,
  models,
  pick,
  watchComfyui,
} from "./models.svelte";

function model(id: string, family: string, available: boolean): Model {
  return {
    id,
    family,
    name: `Model ${id}`,
    available,
    missing: available ? [] : [`diffusion_models/${id}.safetensors`],
    recommended: {
      width: 1024,
      height: 1024,
      steps: 8,
      cfg: 1,
      sampler: "euler",
      scheduler: "simple",
    },
    gacha: { cut: 0.375 },
  };
}

const LIST = [
  model("one", "moss-image", false),
  model("two", "anima", true),
  model("three", "sdxl", true),
  model("four", "anima", false),
];

function answer(payload: unknown, status = 200): Response {
  return new Response(JSON.stringify(payload), { status });
}

describe("pick", () => {
  it("keeps the model asked for while it can be drawn with", () => {
    expect(pick(LIST, "three")).toBe("three");
  });

  it("falls back to the first model that can be drawn with", () => {
    for (const wanted of ["one", "gone", null]) {
      expect(pick(LIST, wanted)).toBe("two");
    }
  });

  it("picks nothing when no model can be drawn with", () => {
    expect(pick([model("one", "sdxl", false)], "one")).toBeNull();
    expect(pick([], null)).toBeNull();
  });
});

describe("groups", () => {
  it("puts the models under their families in a fixed order, keeping theirs", () => {
    const grouped = groups([...LIST, model("five", "future", true)]);
    expect(grouped.map((group) => group.label)).toEqual([
      "SDXL",
      "Anima",
      "MOSS-Image",
      "future",
    ]);
    expect(grouped[1].models.map((m) => m.id)).toEqual(["two", "four"]);
  });

  it("names Krea 2 as its makers do", () => {
    expect(groups([model("k", "krea2", true)])[0].label).toBe("Krea 2");
  });
});

describe("models", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("chooses the model kept from before once the list comes, and keeps a new choice", async () => {
    localStorage.setItem(MODEL_STORAGE_KEY, "three");
    vi.stubGlobal(
      "fetch",
      vi
        .fn<typeof fetch>()
        .mockResolvedValue(answer({ comfyui_error: null, models: LIST })),
    );

    const loading = loadModels();
    expect(models.state).toBe("loading");
    await loading;
    expect(models.state).toBe("ready");
    expect(models.list).toEqual(LIST);
    expect(models.chosen).toBe("three");

    chooseModel("two");
    expect(models.chosen).toBe("two");
    expect(localStorage.getItem(MODEL_STORAGE_KEY)).toBe("two");
  });

  it("does not take a model that cannot be drawn with", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn<typeof fetch>()
        .mockResolvedValue(answer({ comfyui_error: null, models: LIST })),
    );
    await loadModels();
    chooseModel("one");
    expect(models.chosen).toBe("two");
    expect(localStorage.getItem(MODEL_STORAGE_KEY)).not.toBe("one");
  });

  it("holds why ComfyUI could not tell its files, with every model listed", async () => {
    const none = LIST.map((m) => ({ ...m, available: false }));
    vi.stubGlobal(
      "fetch",
      vi
        .fn<typeof fetch>()
        .mockResolvedValue(answer({ comfyui_error: "refused", models: none })),
    );
    await loadModels();
    expect(models.state).toBe("ready");
    expect(models.comfyuiError).toBe("refused");
    expect(models.list).toHaveLength(4);
    expect(models.chosen).toBeNull();
  });

  it("asks again by itself while ComfyUI cannot tell its files, without showing it asks", async () => {
    const none = LIST.map((m) => ({ ...m, available: false }));
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(answer({ comfyui_error: "refused", models: none }))
      .mockResolvedValueOnce(answer({ comfyui_error: "refused", models: none }))
      .mockResolvedValueOnce(answer({ comfyui_error: null, models: LIST }));
    vi.stubGlobal("fetch", fetchMock);
    vi.useFakeTimers();
    try {
      await loadModels();
      const states: string[] = [];
      const following = watchComfyui();
      await vi.advanceTimersByTimeAsync(RECHECK - 1);
      expect(fetchMock).toHaveBeenCalledTimes(1);
      await vi.advanceTimersByTimeAsync(1);
      states.push(models.state);
      expect(models.comfyuiError).toBe("refused");
      await vi.advanceTimersByTimeAsync(RECHECK);
      states.push(models.state);
      expect(models.comfyuiError).toBeNull();
      expect(models.chosen).toBe("two");
      expect(states).toEqual(["ready", "ready"]);
      // once it answers, it is not asked again
      await vi.advanceTimersByTimeAsync(RECHECK * 3);
      expect(fetchMock).toHaveBeenCalledTimes(3);
      following();
    } finally {
      vi.useRealTimers();
    }
  });

  it("tells a failed answer until a retry succeeds", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn<typeof fetch>()
        .mockResolvedValueOnce(answer("", 502))
        .mockResolvedValueOnce(answer({ comfyui_error: null, models: LIST })),
    );
    await loadModels();
    expect(models.state).toBe("error");
    expect(models.list).toEqual([]);
    await loadModels();
    expect(models.state).toBe("ready");
    expect(models.chosen).toBe("two");
  });

  it("labels Ideogram 4.6 and explains missing v0.48 nodes vs missing files", async () => {
    const mod = await import("./models.svelte");
    expect(mod.familyLabel("ideogram-4.6")).toBe("Ideogram 4.6");
    expect(mod.isWordsFamily("ideogram-4.6")).toBe(true);
    expect(mod.supportsLoras("ideogram-4.6")).toBe(false);
    expect(
      mod.modelUnavailableTag({
        available: false,
        missing: [],
        missing_nodes: ["Ideogram4Scheduler (alpha)", "Ideogram46Snapback"],
      }),
    ).toBe("（ComfyUI v0.48以降が必要）");
    expect(
      mod.modelUnavailableTag({
        available: false,
        missing: ["diffusion_models/ideogram.safetensors"],
        missing_nodes: ["Ideogram46Snapback"],
      }),
    ).toBe("（未導入・ComfyUI v0.48以降が必要）");
    expect(
      mod.modelUnavailableReasons({
        available: false,
        missing: [],
        missing_nodes: ["Ideogram4Scheduler (alpha)", "Ideogram46Snapback"],
      })[0],
    ).toContain("Ideogram46Snapback");
  });
});
