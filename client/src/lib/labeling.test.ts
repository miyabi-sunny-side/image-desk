import { describe, expect, it } from "vitest";

import type { Label } from "./api";
import { borne, matching, named } from "./labeling";

const label = (
  id: number,
  name: string,
  reading: string | null = null,
): Label => ({
  id,
  name,
  reading,
  count: 0,
  created: 1,
  updated: 1,
});

const labels = [
  label(1, "Sky", "そら"),
  label(2, "Night Sky"),
  label(3, "robot", "ろぼっと"),
  label(4, "Sea"),
];

describe("the labels offered as one is typed", () => {
  it("are those whose name or reading holds what is typed, those that begin with it first", () => {
    expect(matching(labels, "sky").map((one) => one.name)).toEqual([
      "Sky",
      "Night Sky",
    ]);
    expect(matching(labels, "ろぼ").map((one) => one.name)).toEqual(["robot"]);
    expect(matching(labels, "S").map((one) => one.name)).toEqual([
      "Sky",
      "Sea",
      "Night Sky",
    ]);
    expect(matching(labels, "  ")).toEqual([]);
  });

  it("find the one of a name, told apart neither by case nor by spaces and _", () => {
    expect(named(labels, "night_sky")?.id).toBe(2);
    expect(named(labels, " SKY ")?.id).toBe(1);
    expect(named(labels, "Moon")).toBeNull();
  });
});

describe("the labels pictures bear", () => {
  it("are each told once, with how many of the pictures bear it, the most first", () => {
    expect(
      borne([
        { labels: [{ id: 1, name: "Sky" }] },
        {
          labels: [
            { id: 1, name: "Sky" },
            { id: 4, name: "Sea" },
          ],
        },
        { labels: [] },
      ]),
    ).toEqual([
      { id: 1, name: "Sky", count: 2 },
      { id: 4, name: "Sea", count: 1 },
    ]);
  });
});
