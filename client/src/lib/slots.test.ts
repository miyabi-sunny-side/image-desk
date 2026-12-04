import { describe, expect, it } from "vitest";

import { categoryName, slotName } from "./slots";

/** The slots the dictionary has, as `GET /api/tags/categories` answers them. */
const SLOTS: Record<string, string[]> = {
  appearance: ["anatomy", "demographics", "eyes", "hair"],
  clothing: [
    "accents",
    "bottom",
    "eyewear",
    "footwear",
    "headwear",
    "legwear",
    "outfit",
    "top",
    "underwear",
  ],
  equipment: ["handheld", "weapon"],
  pose: [
    "camera",
    "combat",
    "expression",
    "gesture",
    "interaction",
    "kinetic",
    "physiological",
    "posture",
  ],
  scenery: ["atmosphere", "props", "setting"],
  creature: ["animal"],
  other: [
    "artist",
    "character",
    "copyright",
    "layout",
    "meta",
    "style",
    "unclassified",
  ],
};

describe("the names of the slots", () => {
  it("names every category and slot of the dictionary in Japanese", () => {
    for (const [category, slots] of Object.entries(SLOTS)) {
      expect(categoryName(category), category).toMatch(/[ぁ-んァ-ヶ一-龯]/);
      for (const slot of slots) {
        expect(slotName(`${category}:${slot}`), slot).toMatch(
          /[ぁ-んァ-ヶ一-龯]/,
        );
      }
    }
    const names = Object.entries(SLOTS).flatMap(([category, slots]) =>
      slots.map((slot) => slotName(`${category}:${slot}`)),
    );
    expect(new Set(names).size, "each its own").toBe(names.length);
  });

  it("tells one it does not know by its own words", () => {
    expect(slotName("other:custom")).toBe("custom");
    expect(slotName("plain")).toBe("plain");
    expect(categoryName("unknown")).toBe("unknown");
  });
});
