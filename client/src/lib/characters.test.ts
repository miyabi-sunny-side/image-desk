import { describe, expect, it } from "vitest";

import type { Character } from "./api";
import { appended } from "./characters";

const character = (
  id: number,
  name: string,
  pictures: number[],
): Character => ({
  id,
  name,
  reading: null,
  memo: "",
  tags: "",
  description: "",
  created: 1,
  updated: 1,
  pictures: pictures.map((picture) => ({
    id: picture,
    role: "",
    width: 1024,
    height: 1024,
    picture: `/api/finals/${picture}/picture`,
    small: `/api/finals/${picture}/small`,
  })),
});

describe("the pictures of a character", () => {
  it("take the pictures added at their end, each once, keeping the roles they had", () => {
    expect(
      appended(
        [
          { id: 3, role: "正面" },
          { id: 5, role: "" },
        ],
        [7, 3, 9, 7],
      ),
    ).toEqual({
      pictures: [
        { id: 3, role: "正面" },
        { id: 5, role: "" },
        { id: 7, role: "" },
        { id: 9, role: "" },
      ],
      added: 2,
      already: 1,
    });
    expect(appended([], [])).toEqual({ pictures: [], added: 0, already: 0 });
    // as a character tells them, with where they are fetched: given back as they are given
    expect(
      appended(character(1, "Sample", [4]).pictures, [5]).pictures,
    ).toEqual([
      { id: 4, role: "" },
      { id: 5, role: "" },
    ]);
  });
});
