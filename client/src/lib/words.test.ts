import { describe, expect, it } from "vitest";

import type { Candidate } from "./api";
import {
  cellLabel,
  counts,
  draftSize,
  finalStateName,
  stateName,
  when,
} from "./words";

function candidate(more: Partial<Candidate> = {}): Candidate {
  return {
    id: 1,
    seed: 20261204,
    state: "done",
    error: null,
    started: null,
    finished: null,
    final: null,
    ...more,
  };
}

describe("the words of the page", () => {
  it("names where a picture stands", () => {
    expect(
      (["waiting", "running", "done", "failed", "cancelled"] as const).map(
        stateName,
      ),
    ).toEqual(["待機中", "生成中", "完成", "失敗", "取り消し"]);
  });

  it("names where a finished drawing of a candidate stands", () => {
    expect(
      (["waiting", "running", "done", "failed", "cancelled"] as const).map(
        finalStateName,
      ),
    ).toEqual(["描画待ち", "描画中", "描画済", "描画失敗", "描画取り消し"]);
  });

  it("tells a candidate by its place, its seed, where it stands and its finished picture", () => {
    expect(cellLabel(candidate(), 2, 25)).toBe("3/25 seed 20261204 完成");
    expect(
      cellLabel(
        candidate({ state: "failed", error: "CUDA out of memory" }),
        0,
        3,
      ),
    ).toBe("1/3 seed 20261204 失敗: CUDA out of memory");
    expect(
      cellLabel(candidate({ final: { id: 9, state: "running" } }), 0, 1),
    ).toBe("1/1 seed 20261204 完成、描画中");
    expect(
      cellLabel(candidate({ final: { id: 9, state: "waiting" } }), 0, 1),
    ).toBe("1/1 seed 20261204 完成、描画待ち");
    expect(
      cellLabel(candidate({ final: { id: 9, state: "done" } }), 0, 1),
    ).toBe("1/1 seed 20261204 完成、描画済");
  });

  it("counts the candidates by where they stand", () => {
    const all = [
      candidate({ state: "done" }),
      candidate({ state: "done" }),
      candidate({ state: "running" }),
      candidate({ state: "waiting" }),
      candidate({ state: "failed" }),
      candidate({ state: "cancelled" }),
    ];
    expect(counts(all)).toEqual({
      done: 2,
      open: 2,
      failed: 1,
      cancelled: 1,
      total: 6,
    });
  });

  it("tells the size of a draft as the desk shrinks it: its longest side 384", () => {
    expect(draftSize(1024, 1344)).toEqual([293, 384]);
    expect(draftSize(1344, 1024)).toEqual([384, 293]);
    expect(draftSize(1024, 1024)).toEqual([384, 384]);
    expect(draftSize(320, 256)).toEqual([320, 256]);
  });

  it("tells when, as short as the day allows", () => {
    const now = new Date(2026, 11, 4, 18, 0).getTime();
    expect(when(new Date(2026, 11, 4, 5, 7).getTime(), now)).toBe("05:07");
    expect(when(new Date(2026, 0, 9, 23, 30).getTime(), now)).toBe("1/9 23:30");
    expect(when(new Date(2025, 11, 31, 9, 0).getTime(), now)).toBe(
      "2025/12/31 09:00",
    );
  });
});
