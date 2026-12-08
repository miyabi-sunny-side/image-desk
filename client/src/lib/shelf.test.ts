import { describe, expect, it } from "vitest";

import type { Final, Recipe } from "./api";
import { kindOf, madeWith, markOf, nameOf, sizeOf, toggled } from "./shelf";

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
    const made = (tool: "upscale" | "cutout", scale?: 2 | 4) =>
      final({
        kind: "edit",
        recipe: {
          ...recipe(null),
          family: null,
          positive: "",
          tool,
          ...(scale === undefined ? {} : { tool_options: { scale } }),
        },
      });
    expect(nameOf(made("upscale"))).toBe("2倍");
    expect(nameOf(made("upscale", 4))).toBe("4倍");
    expect(nameOf(made("cutout"))).toBe("切り抜き");
    expect(nameOf(final({ kind: "gacha", recipe: recipe({ cut: 0.4 }) }))).toBe(
      "描画",
    );
    expect(nameOf(final({ kind: "edit", recipe: recipe(null) }))).toBe("加工");
    expect(nameOf(final({ kind: "import", recipe: null }))).toBe("取り込み");
  });
});

describe("the model an edit of the shelf was made with", () => {
  const edit = (model: string, family: string | null) =>
    final({ kind: "edit", recipe: { ...recipe(null), model, family } });
  const models = [
    { id: "p-image-oss", name: "P-Image-OSS" },
    { id: "minimax-h3-image", name: "MiniMax H3-Image" },
  ];

  it("is told by its name, so that the edits several models made are told apart", () => {
    expect(madeWith(edit("p-image-oss", "p-h3-image"), models)).toBe(
      "P-Image-OSS",
    );
    expect(madeWith(edit("minimax-h3-image", "minimax-h3-image"), models)).toBe(
      "MiniMax H3-Image",
    );
  });

  it("is told by its family, else its id, once it is not offered", () => {
    expect(madeWith(edit("gone", "qwen-image-2.1"), models)).toBe(
      "Qwen-Image 2.1",
    );
    expect(madeWith(edit("gone", null), models)).toBe("gone");
  });

  it("follows the name of the picture on its cell", () => {
    expect(markOf(edit("p-image-oss", "p-h3-image"), models)).toBe(
      "加工・P-Image-OSS",
    );
    expect(markOf(final({ kind: "import" }), models)).toBe("取り込み");
  });

  it("is not told of a gacha, a picture brought or one a tool made", () => {
    expect(madeWith(final({ recipe: recipe({ cut: 0.4 }) }), models)).toBe(
      null,
    );
    expect(madeWith(final({ kind: "import" }), models)).toBe(null);
    expect(
      madeWith(
        final({
          kind: "edit",
          recipe: { ...recipe(null), family: null, tool: "upscale" },
        }),
        models,
      ),
    ).toBe(null);
  });
});
