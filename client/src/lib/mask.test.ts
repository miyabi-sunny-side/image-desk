import { describe, expect, it } from "vitest";

import {
  withheld,
  coverage,
  feathered,
  featherOf,
  rasterized,
  redone,
  stroked,
  undone,
  type Hands,
  type Stroke,
} from "./mask";

/** The rows of a mask, # where painted. */
function drawn(mask: Uint8Array, width: number): string[] {
  const rows: string[] = [];
  for (let at = 0; at < mask.length; at += width) {
    rows.push(
      [...mask.slice(at, at + width)].map((v) => (v ? "#" : ".")).join(""),
    );
  }
  return rows;
}

const paint = (radius: number, ...points: [number, number][]): Stroke => ({
  kind: "paint",
  radius,
  points: points.map(([x, y]) => ({ x, y })),
});

describe("the mask painted", () => {
  it("is the picture's size, painted within the radius of the line of each hand, unbroken between far points", () => {
    // pixels are measured at their centres
    const mask = rasterized([paint(1, [2.5, 2.5], [9.5, 2.5])], 12, 5);
    expect(mask.length).toBe(60);
    expect(drawn(mask, 12)).toEqual([
      "............",
      "..########..",
      ".##########.",
      "..########..",
      "............",
    ]);
  });

  it("is erased where an eraser goes, and cleared whole", () => {
    const erase: Stroke = {
      kind: "erase",
      radius: 1,
      points: [{ x: 5.5, y: 2.5 }],
    };
    expect(
      drawn(
        rasterized([paint(1, [2.5, 2.5], [9.5, 2.5]), erase], 12, 5),
        12,
      )[2],
    ).toBe(".###...####.");
    expect(
      coverage(rasterized([paint(1, [1.5, 1.5]), { kind: "clear" }], 12, 5)),
    ).toBe("none");
  });

  it("tells whether it paints nothing, some or all of the picture", () => {
    expect(coverage(rasterized([], 4, 4))).toBe("none");
    expect(coverage(rasterized([paint(1, [1, 1])], 4, 4))).toBe("some");
    expect(coverage(rasterized([paint(9, [2, 2])], 4, 4))).toBe("all");
  });
});

describe("the edges of the mask sent", () => {
  it("blur inward alone: nothing past what is painted, 0 at the edge, 1 a feather within", () => {
    const side = 40;
    const mask = new Uint8Array(side * side);
    for (let y = 10; y < 30; y += 1) {
      mask.fill(1, y * side + 10, y * side + 30);
    }
    const out = feathered(mask, side, side, 4);
    const at = (x: number, y: number) => out[y * side + x];
    for (let at2 = 0; at2 < mask.length; at2 += 1) {
      if (mask[at2] === 0) {
        expect(out[at2], "nothing past what is painted").toBe(0);
      }
    }
    expect(at(10, 20), "at the edge").toBeLessThan(0.3);
    expect(at(20, 20), "a feather within").toBeGreaterThan(0.99);
    expect(at(11, 20)).toBeGreaterThan(at(10, 20));
    expect(at(13, 20)).toBeGreaterThan(at(11, 20));
  });

  it("are sharp with no feather, and blur a share of the shorter side by default", () => {
    const mask = new Uint8Array([0, 1, 1, 0]);
    expect([...feathered(mask, 4, 1, 0)]).toEqual([0, 1, 1, 0]);
    expect(featherOf(1024, 768)).toBe(12);
    expect(featherOf(64, 64)).toBe(2);
  });
});

describe("the hands", () => {
  it("are undone one at a time and done again, and a new one lets go of what was undone", () => {
    const a = paint(1, [0, 0]);
    const b = paint(1, [1, 1]);
    let hands: Hands = { done: [], undone: [] };
    hands = stroked(stroked(hands, a), b);
    hands = undone(hands);
    expect(hands).toEqual({ done: [a], undone: [b] });
    expect(redone(hands)).toEqual({ done: [a, b], undone: [] });
    expect(undone(undone(undone(hands)))).toEqual({ done: [], undone: [b, a] });
    expect(stroked(hands, b).undone).toEqual([]);
  });
});

describe("why the mask cannot be asked with yet", () => {
  it("tells what is missing before asking, and nothing once it can be asked", () => {
    expect(withheld("none", "a bucket")).toBe(
      "塗った所がありません。描き直す所を塗ってください",
    );
    expect(withheld("all", "a bucket")).toBe(
      "絵の全部を塗ると描き直せません。全体を変えるなら加工を使ってください",
    );
    expect(withheld("some", "  ")).toBe("描くものを入力してください");
    expect(withheld("some", "a bucket")).toBeNull();
  });
});
