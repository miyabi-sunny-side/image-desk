import { describe, expect, it } from "vitest";

import { cues } from "./cues";

describe("the cues of a box that scrolls", () => {
  it("show none while all it holds is seen", () => {
    expect(cues({ top: 0, seen: 400, whole: 400 })).toEqual({
      above: false,
      below: false,
    });
  });

  it("show what lies below at its top, and what lies above once scrolled", () => {
    expect(cues({ top: 0, seen: 400, whole: 600 })).toEqual({
      above: false,
      below: true,
    });
    expect(cues({ top: 100, seen: 400, whole: 600 })).toEqual({
      above: true,
      below: true,
    });
    expect(cues({ top: 200, seen: 400, whole: 600 })).toEqual({
      above: true,
      below: false,
    });
  });

  it("take a part of a pixel left by a zoomed page for its end", () => {
    expect(cues({ top: 199.5, seen: 400, whole: 600 })).toEqual({
      above: true,
      below: false,
    });
    expect(cues({ top: 0.5, seen: 400, whole: 400.5 })).toEqual({
      above: false,
      below: false,
    });
  });
});
