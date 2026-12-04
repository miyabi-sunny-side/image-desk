import { describe, expect, it } from "vitest";

import { LARGEST, refusal } from "./imports.svelte";

describe("a picture brought", () => {
  it("is taken as PNG, JPEG or WebP, up to what the desk takes", () => {
    for (const type of ["image/png", "image/jpeg", "image/webp"]) {
      expect(refusal({ name: "a", type, size: 10 }), type).toBeNull();
    }
  });

  it("is refused, with why, when it is of another kind or too large", () => {
    expect(refusal({ name: "notes.txt", type: "text/plain", size: 10 })).toBe(
      "notes.txt: PNG・JPEG・WebPではありません",
    );
    expect(refusal({ name: "a.gif", type: "image/gif", size: 10 })).toBe(
      "a.gif: PNG・JPEG・WebPではありません",
    );
    expect(
      refusal({ name: "big.png", type: "image/png", size: LARGEST + 1 }),
    ).toBe("big.png: 大きすぎます（64MBまで）");
  });
});
