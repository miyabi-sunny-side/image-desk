import { describe, expect, it } from "vitest";

import { onDate, postCount } from "./words";

describe("more words of the page", () => {
  it("tells a date and a time in full", () => {
    expect(onDate(new Date(2026, 11, 4, 9, 5).getTime())).toBe(
      "2026/12/04 09:05",
    );
  });

  it("tells how many posts a tag has, short", () => {
    expect([0, 999, 1234, 12_345, 123_456, 1_234_567].map(postCount)).toEqual([
      "0",
      "999",
      "1,234",
      "1.2万",
      "12万",
      "123万",
    ]);
  });
});
