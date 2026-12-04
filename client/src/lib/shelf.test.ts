import { describe, expect, it } from "vitest";

import type { Final, Recipe } from "./api";
import { kindOf, sizeOf, toggled } from "./shelf";

const recipe = (gacha: Recipe["gacha"]): Recipe => ({
  model: "m",
  family: "anima",
  positive: "sky",
  negative: "",
  settings: {
    width: 832,
    height: 1216,
    steps: 8,
    cfg: 1,
    sampler: "euler",
    scheduler: "simple",
  },
  gacha,
});

const final = (more: Partial<Final>): Final => ({
  id: 1,
  gacha: null,
  candidate: null,
  seed: 1,
  state: "done",
  error: null,
  created: 1,
  started: null,
  finished: null,
  recipe: null,
  ...more,
});

describe("a picture of the shelf", () => {
  it("has the size it tells, else the one it was asked to be drawn at", () => {
    expect(sizeOf(final({ width: 1024, height: 768 }))).toEqual({
      width: 1024,
      height: 768,
    });
    expect(sizeOf(final({ recipe: recipe({ cut: 0.4 }) }))).toEqual({
      width: 832,
      height: 1216,
    });
  });

  it("is of the kind it tells, else of what its recipe says", () => {
    expect(kindOf(final({ kind: "import" }))).toBe("import");
    expect(kindOf(final({ recipe: recipe({ cut: 0.4 }) }))).toBe("gacha");
    expect(kindOf(final({ recipe: recipe(null) }))).toBe("edit");
    expect(kindOf(final({}))).toBe("import");
  });
});

describe("the pictures chosen on the shelf", () => {
  it("are chosen in the order they are, and let go of again", () => {
    expect(toggled([], 4)).toEqual([4]);
    expect(toggled([4], 9)).toEqual([4, 9]);
    expect(toggled([4, 9, 2], 9)).toEqual([4, 2]);
  });
});
