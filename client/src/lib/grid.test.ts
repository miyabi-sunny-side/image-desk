import { describe, expect, it } from "vitest";

import { moved } from "./grid";

// three gachas: 7, 2 and 5 cells, in rows of 3 (`C`)
//   0 1 2      0 1      0 1 2
//   3 4 5               3 4
//   6
const SIZES = [7, 2, 5];
const C = [3, 3, 3];
const at = (gacha: number, index: number) => ({ gacha, index });

describe("moving among the cells", () => {
  it("goes left and right in reading order, on into the next gacha and back", () => {
    expect(moved(SIZES, C, at(0, 4), "right")).toEqual(at(0, 5));
    expect(moved(SIZES, C, at(0, 6), "right")).toEqual(at(1, 0));
    expect(moved(SIZES, C, at(1, 0), "left")).toEqual(at(0, 6));
    expect(moved(SIZES, C, at(0, 3), "left")).toEqual(at(0, 2));
  });

  it("goes up and down a row, keeping the column when the next gacha has it", () => {
    expect(moved(SIZES, C, at(0, 1), "down")).toEqual(at(0, 4));
    expect(
      moved(SIZES, C, at(0, 4), "down"),
      "the last cell when the row below is short",
    ).toEqual(at(0, 6));
    expect(moved(SIZES, C, at(0, 6), "down")).toEqual(at(1, 0));
    expect(moved(SIZES, C, at(1, 1), "down")).toEqual(at(2, 1));
    expect(
      moved(SIZES, C, at(2, 2), "up"),
      "the last cell when the row above is short",
    ).toEqual(at(1, 1));
    expect(moved(SIZES, C, at(1, 0), "up")).toEqual(at(0, 6));
    expect(moved(SIZES, C, at(2, 4), "up")).toEqual(at(2, 1));
    expect(moved(SIZES, C, at(0, 5), "down")).toEqual(at(0, 6));
  });

  it("stays at the ends of the whole", () => {
    expect(moved(SIZES, C, at(0, 0), "left")).toEqual(at(0, 0));
    expect(moved(SIZES, C, at(0, 2), "up")).toEqual(at(0, 2));
    expect(moved(SIZES, C, at(2, 4), "right")).toEqual(at(2, 4));
    expect(moved(SIZES, C, at(2, 3), "down")).toEqual(at(2, 3));
  });

  it("goes past a gacha of no cells, and holds in one row of them all", () => {
    expect(moved([2, 0, 1], [3, 3, 3], at(0, 1), "right")).toEqual(at(2, 0));
    expect(moved([2, 0, 1], [3, 3, 3], at(2, 0), "up")).toEqual(at(0, 0));
    expect(moved([4], [4], at(0, 2), "down")).toEqual(at(0, 2));
    expect(
      moved([4], [0], at(0, 2), "right"),
      "no columns are taken as one row",
    ).toEqual(at(0, 3));
  });

  it("goes between a strip of one row and the grids below it, each in its own columns", () => {
    // a strip of 9 in one row, then gachas of 7 and 4 in rows of 6
    const sizes = [9, 7, 4];
    const columns = [9, 6, 6];
    expect(moved(sizes, columns, at(0, 2), "down")).toEqual(at(1, 2));
    expect(
      moved(sizes, columns, at(0, 8), "down"),
      "the last cell of the first row below",
    ).toEqual(at(1, 5));
    expect(moved(sizes, columns, at(1, 3), "up")).toEqual(at(0, 3));
    expect(moved(sizes, columns, at(1, 6), "down")).toEqual(at(2, 0));
    expect(
      moved(sizes, columns, at(2, 3), "up"),
      "the last row above, in its column",
    ).toEqual(at(1, 6));
    expect(moved(sizes, columns, at(0, 4), "up")).toEqual(at(0, 4));
  });
});
