import { describe, expect, it } from "vitest";

import type { Model, Recipe } from "./api";
import {
  COUNT_DEFAULT,
  SEED_MAX,
  SHAPES,
  check,
  emptyDraft,
  filled,
  restored,
  shapeOf,
  shaped,
  sized,
  swapped,
} from "./form";

const MODEL: Model = {
  id: "tall",
  family: "sdxl",
  name: "Tall",
  available: true,
  missing: [],
  recommended: {
    width: 1024,
    height: 1344,
    steps: 28,
    cfg: 5,
    sampler: "euler",
    scheduler: "normal",
  },
  gacha: { cut: 0.25 },
};

const RECIPE: Recipe = {
  model: "tall",
  family: "sdxl",
  positive: "a lighthouse on a cliff",
  negative: "blurry",
  settings: {
    width: 832,
    height: 1216,
    steps: 28,
    cfg: 5,
    sampler: "euler",
    scheduler: "normal",
  },
  gacha: { cut: 0.25 },
};

describe("the gacha form", () => {
  it("starts with 25 pictures of the size the model recommends", () => {
    const draft = sized(emptyDraft(), MODEL);
    expect(draft.count).toBe(COUNT_DEFAULT);
    expect(COUNT_DEFAULT).toBe(25);
    expect([draft.width, draft.height]).toEqual([1024, 1344]);
    expect(draft.model).toBe("tall");
    expect(draft.seed).toBeNull();
  });

  it("turns the size on its side", () => {
    const draft = swapped(sized(emptyDraft(), MODEL));
    expect([draft.width, draft.height]).toEqual([1344, 1024]);
  });

  it("asks for what is filled in, and leaves the seed to the desk when it is empty", () => {
    const draft = {
      ...sized(emptyDraft(), MODEL),
      positive: "  a lighthouse  ",
      negative: "blurry",
    };
    expect(check(draft, "tall")).toEqual({
      asked: {
        model: "tall",
        positive: "  a lighthouse  ",
        negative: "blurry",
        width: 1024,
        height: 1344,
        count: 25,
      },
    });
    expect(check({ ...draft, seed: 0 }, "tall")).toEqual({
      asked: expect.objectContaining({ seed: 0 }),
    });
  });

  it("tells each field that cannot be drawn, in words", () => {
    const draft = {
      ...emptyDraft(),
      positive: " \n ",
      width: 1000,
      height: null,
      count: 0,
      seed: 1.5,
    };
    const checked = check(draft, null);
    expect("errors" in checked && checked.errors).toEqual({
      model: "使えるモデルがありません",
      positive: "プロンプトを入力してください",
      width: "幅は 256〜2048 の 16 の倍数にしてください",
      height: "高さは 256〜2048 の 16 の倍数にしてください",
      count: "枚数は 1〜100 にしてください",
      seed: `seed は 0〜${SEED_MAX} の整数にしてください`,
    });
  });

  it("keeps the last seed of the gacha within what the desk takes", () => {
    const draft = { ...sized(emptyDraft(), MODEL), positive: "a", count: 3 };
    expect("asked" in check({ ...draft, seed: SEED_MAX - 2 }, "tall")).toBe(
      true,
    );
    const over = check({ ...draft, seed: SEED_MAX - 1 }, "tall");
    expect("errors" in over && over.errors.seed).toBe(
      `seed は 0〜${SEED_MAX - 2} の整数にしてください`,
    );
    for (const width of [240, 2064, 1032]) {
      expect("errors" in check({ ...draft, width }, "tall")).toBe(true);
    }
    for (const count of [1, 100]) {
      expect("asked" in check({ ...draft, count }, "tall")).toBe(true);
    }
    expect("errors" in check({ ...draft, count: 101 }, "tall")).toBe(true);
    expect("errors" in check({ ...draft, count: 2.5 }, "tall")).toBe(true);
  });

  it("is filled in again from a gacha drawn before, but for its seed", () => {
    const draft = filled({ ...emptyDraft(), seed: 7 }, RECIPE, 12);
    expect(draft).toEqual({
      model: "tall",
      positive: "a lighthouse on a cliff",
      negative: "blurry",
      width: 832,
      height: 1216,
      count: 12,
      seed: null,
      steps: null,
      cfg: null,
      controlnets: [],
      pose_id: null,
      apply_pose_tags: true,
    });
  });

  it("includes optional steps and cfg overrides when set, and rejects out-of-range values", () => {
    const base = {
      ...sized(emptyDraft(), MODEL),
      positive: "a lighthouse",
    };
    expect(check({ ...base, steps: 32, cfg: 6.5 }, "tall")).toEqual({
      asked: expect.objectContaining({ steps: 32, cfg: 6.5 }),
    });
    for (const badSteps of [0, 151, 12.5]) {
      const res = check({ ...base, steps: badSteps }, "tall");
      expect("errors" in res && res.errors.steps).toBe(
        "ステップ数は 1〜150 の整数にしてください",
      );
    }
    for (const badCfg of [0.5, 30.5]) {
      const res = check({ ...base, cfg: badCfg }, "tall");
      expect("errors" in res && res.errors.cfg).toBe(
        "CFG は 1〜30 の範囲にしてください",
      );
    }
  });

  it("restores what was kept of it, and only what it can use", () => {
    expect(restored(null)).toEqual(emptyDraft());
    expect(restored("not json")).toEqual(emptyDraft());
    const kept = JSON.stringify({
      model: "tall",
      positive: "a cat",
      negative: 3,
      width: 832,
      height: "x",
      count: 10,
      seed: 99,
    });
    expect(restored(kept)).toEqual({
      ...emptyDraft(),
      model: "tall",
      positive: "a cat",
      width: 832,
      count: 10,
    });
  });
});

describe("shaped", () => {
  const square = { width: 1024, height: 1024 };

  it("takes each shape at about the pixels the model recommends, on sides of 64", () => {
    expect(SHAPES.map((shape) => shaped(shape.ratio, square))).toEqual([
      { width: 832, height: 1216 },
      { width: 1024, height: 1024 },
      { width: 1216, height: 832 },
      { width: 1344, height: 768 },
    ]);
  });

  it("holds no more pixels than a model that recommends a smaller or an oblong size", () => {
    expect(shaped([2, 3], { width: 768, height: 768 })).toEqual({
      width: 576,
      height: 896,
    });
    expect(shaped([1, 1], { width: 832, height: 1216 })).toEqual({
      width: 960,
      height: 960,
    });
  });

  it("stays within the sides the desk draws", () => {
    expect(shaped([16, 9], { width: 256, height: 256 })).toEqual({
      width: 320,
      height: 256,
    });
    expect(shaped([16, 9], { width: 2048, height: 2048 })).toEqual({
      width: 2048,
      height: 1536,
    });
  });
});

describe("shapeOf", () => {
  const square = { width: 1024, height: 1024 };

  it("names the shape a size is of, and none for a size of one's own", () => {
    expect(shapeOf(832, 1216, square)).toBe("portrait");
    expect(shapeOf(1024, 1024, square)).toBe("square");
    expect(shapeOf(1344, 768, square)).toBe("wide");
    expect(shapeOf(1000, 1000, square)).toBeNull();
    expect(shapeOf(null, 1024, square)).toBeNull();
  });
});
