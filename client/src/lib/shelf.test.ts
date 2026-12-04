import { describe, expect, it } from "vitest";

import type { Final, Recipe } from "./api";
import { kindOf, nameOf, sizeOf, toggled } from "./shelf";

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

describe("the name of a picture of the shelf", () => {
  it("is what a tool did, for a picture a tool made, else its kind", () => {
    const made = (tool: "upscale" | "cutout") =>
      final({
        kind: "edit",
        recipe: { ...recipe(null), family: null, positive: "", tool },
      });
    expect(nameOf(made("upscale"))).toBe("2倍");
    expect(nameOf(made("cutout"))).toBe("切り抜き");
    expect(nameOf(final({ kind: "edit", recipe: recipe(null) }))).toBe("加工");
    expect(nameOf(final({ kind: "import", recipe: null }))).toBe("取り込み");
  });
});
