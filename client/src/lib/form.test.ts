import { describe, expect, it } from "vitest";

import type { Model, Recipe } from "./api";
import {
  COUNT_DEFAULT,
  SEED_MAX,
  check,
  emptyDraft,
  filled,
  restored,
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
    });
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
