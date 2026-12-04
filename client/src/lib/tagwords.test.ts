import { describe, expect, it } from "vitest";

import type { TagProgress, TagStatus } from "./api";
import { amount, standing, sent, sourceName, stageName } from "./tagwords";

function progress(more: Partial<TagProgress> = {}): TagProgress {
  return {
    state: "idle",
    stage: null,
    source: null,
    done: 0,
    total: 0,
    error: null,
    started: null,
    finished: null,
    ...more,
  };
}

function status(more: Partial<TagStatus> = {}): TagStatus {
  return {
    installed: null,
    latest: "1-abc",
    current: false,
    restricted_categories: false,
    sources: [],
    fetch: progress(),
    ...more,
  };
}

const INSTALLED = { version: "1-abc", built: 0, tags: 152648 };

describe("where the dictionary stands", () => {
  it("tells none fetched, as a state of its own and no failure", () => {
    expect(standing(status())).toBe("none");
  });

  it("tells one in use, the latest or not", () => {
    expect(standing(status({ installed: INSTALLED, current: true }))).toBe(
      "current",
    );
    expect(standing(status({ installed: INSTALLED, current: false }))).toBe(
      "outdated",
    );
  });

  it("tells a fetch running, failed or stopped over what is in use", () => {
    for (const state of ["running", "failed", "stopped"] as const) {
      expect(
        standing(
          status({
            installed: INSTALLED,
            current: true,
            fetch: progress({ state }),
          }),
        ),
      ).toBe(state);
    }
    expect(
      standing(
        status({
          fetch: progress({ state: "done" }),
          installed: INSTALLED,
          current: true,
        }),
      ),
      "a fetch done is the dictionary in use",
    ).toBe("current");
  });
});

describe("the words of a fetch", () => {
  it("names its stages and its sources", () => {
    expect(
      (
        ["fetching", "unpacking", "reading", "writing", "installing"] as const
      ).map(stageName),
    ).toEqual(["取得中", "展開中", "読み込み中", "書き込み中", "入れ替え中"]);
    expect(
      ["taxonomy", "translations", "groups", "readings", "other"].map(
        sourceName,
      ),
    ).toEqual(["分類", "日本語訳", "タググループ", "読みの辞書", "other"]);
  });

  it("tells how much is done: bytes as MB, rows as a count, nothing when unknown", () => {
    expect(
      amount(
        progress({ stage: "fetching", done: 12_582_912, total: 41_943_040 }),
      ),
    ).toBe("12.0 / 40.0 MB");
    expect(
      amount(progress({ stage: "writing", done: 52000, total: 171768 })),
    ).toBe("52,000 / 171,768 件");
    expect(amount(progress({ stage: "reading" }))).toBe("");
  });
});

describe("an override as it is sent", () => {
  it("sends each value given, trimmed, and leaves the others to the dictionary", () => {
    expect(
      sent({ ja: " 赤髪 ", reading: "", slot: "appearance:hair" }),
    ).toEqual({
      ja: "赤髪",
      slot: "appearance:hair",
    });
  });

  it("is nothing to keep when every value is left to the dictionary", () => {
    expect(sent({ ja: "  ", reading: "", slot: "" })).toBeNull();
  });
});
