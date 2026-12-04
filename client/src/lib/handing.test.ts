import { describe, expect, it } from "vitest";

import { chosenLabel, outcome, reason, summary } from "./handing";

const labels = [
  { id: "a1", name: "First" },
  { id: "b2", name: "Second" },
];

describe("the label pictures are handed on under", () => {
  it("is the one chosen last while video-desk has it, else its first", () => {
    expect(chosenLabel(labels, "b2")).toBe("b2");
    expect(chosenLabel(labels, "gone")).toBe("a1");
    expect(chosenLabel(labels, null)).toBe("a1");
    expect(chosenLabel([], "b2")).toBeNull();
  });
});

describe("what came of the pictures handed on", () => {
  it("is told for each: in, there already, or not, with why", () => {
    expect(outcome({ picture: 1, asset: "x", existed: false })).toEqual({
      text: "入りました",
      failed: false,
    });
    expect(outcome({ picture: 1, asset: "x", existed: true })).toEqual({
      text: "既にありました（ラベルを足しました）",
      failed: false,
    });
    expect(
      outcome({ picture: 9, existed: false, error: "no picture 9" }),
    ).toEqual({ text: "送れませんでした: 棚にありません", failed: true });
  });

  it("is summed up, the failures apart", () => {
    const sent = (existed: boolean, error?: string) => ({
      picture: 1,
      existed,
      ...(error === undefined ? { asset: "x" } : { error }),
    });
    expect(summary([sent(false), sent(false)])).toBe("2枚が入りました");
    expect(
      summary([sent(false), sent(true), sent(false, "no picture 3")]),
    ).toBe("3枚中、1枚が入り、1枚は既にありました。1枚は送れませんでした");
    expect(summary([sent(true)])).toBe("1枚は既にありました");
    expect(summary([sent(false, "no picture 3")])).toBe(
      "1枚は送れませんでした",
    );
  });

  it("is told why in short Japanese where it is known, else as it came", () => {
    expect(reason("video-desk cannot be reached")).toBe(
      "video-desk に届きません",
    );
    expect(reason("video-desk did not answer in 30 seconds")).toBe(
      "video-desk が30秒答えません",
    );
    expect(reason("video-desk answered HTTP 500 (storage)")).toBe(
      "video-desk が HTTP 500 で断りました（storage）",
    );
    expect(reason("video-desk answered HTTP 503")).toBe(
      "video-desk が HTTP 503 で断りました",
    );
    expect(reason("no picture 12")).toBe("棚にありません");
    expect(reason("the picture of 12 is not drawn: it is Waiting")).toBe(
      "まだ描けていません",
    );
    expect(reason("label: video-desk has no such label")).toBe(
      "video-desk にそのラベルがありません",
    );
    expect(reason("something else")).toBe("something else");
  });
});
