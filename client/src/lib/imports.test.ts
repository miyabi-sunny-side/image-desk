import { describe, expect, it } from "vitest";

import { LARGEST, refusal, refused } from "./imports.svelte";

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

describe("why the desk refused a picture brought", () => {
  it("is told in short Japanese where it is known, and as it came where it is not", () => {
    expect(refused("the PNG is broken: it tells no size")).toBe(
      "PNGが壊れています",
    );
    expect(refused("the JPEG is broken: unexpected end")).toBe(
      "JPEGが壊れています",
    );
    expect(refused("the WebP is broken: bad header")).toBe(
      "WebPが壊れています",
    );
    expect(refused("the picture is no PNG it can read: oops")).toBe(
      "PNGが読めません",
    );
    expect(refused("the picture is no PNG, JPEG or WebP")).toBe(
      "PNG・JPEG・WebPではありません",
    );
    expect(
      refused("the picture is 9000x100: its sides are 8192 pixels at most"),
    ).toBe("大きすぎます（9000×100。1辺は8192pxまで）");
    expect(
      refused("the picture is 8000x8000: it is 40000000 pixels at most"),
    ).toBe("大きすぎます（8000×8000。4000万画素まで）");
    expect(refused("the picture is too large")).toBe("大きすぎます");
    expect(refused("something else")).toBe("something else");
  });
});
