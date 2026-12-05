import { describe, expect, it, vi } from "vitest";

import type { Choice } from "./actionMenu";
import type { Candidate, Final, JobState, Tool } from "./api";
import {
  candidateChoices,
  finalChoices,
  toolChoices,
  type CandidateDoes,
  type FinalDoes,
} from "./imageActions";

const TOOLS: Tool[] = [
  {
    id: "sr",
    kind: "kandinsky-imagesr",
    does: "upscale",
    name: "SR",
    available: true,
    missing: [],
    nodes: true,
  },
  {
    id: "cut",
    kind: "ben3",
    does: "cutout",
    name: "Cut",
    available: false,
    missing: [],
    nodes: false,
  },
];

function final(state: JobState, more: Partial<Final> = {}): Final {
  return {
    id: 7,
    gacha: null,
    candidate: null,
    seed: 1,
    state,
    error: null,
    created: 0,
    started: null,
    finished: null,
    recipe: null,
    ...more,
  };
}

function candidate(state: JobState, mark: JobState | null = null): Candidate {
  return {
    id: 3,
    seed: 1,
    state,
    error: null,
    started: null,
    finished: null,
    final: mark === null ? null : { id: 9, state: mark },
  };
}

function finalDoes(): FinalDoes {
  return {
    open: vi.fn(),
    relay: vi.fn(),
    inpaint: vi.fn(),
    album: vi.fn(),
    label: vi.fn(),
    bundle: vi.fn(),
    tool: vi.fn(),
    apply: vi.fn(),
    save: vi.fn(),
    cancel: vi.fn(),
    remove: vi.fn(),
  };
}

function candidateDoes(): CandidateDoes {
  return {
    open: vi.fn(),
    askFinal: vi.fn(),
    openFinal: vi.fn(),
    cancelFinal: vi.fn(),
    reuse: vi.fn(),
    save: vi.fn(),
  };
}

/** The names of `choices`, a line before each that begins a group. */
function names(choices: Choice[]): string[] {
  return choices.flatMap((choice) =>
    choice.apart === true ? ["—", choice.label] : [choice.label],
  );
}

function named(choices: Choice[], label: string): Choice {
  return choices.find((choice) => choice.label === label)!;
}

const CAN = { tools: TOOLS, sending: false, inpaint: true };

describe("toolChoices", () => {
  it("names each work of the tools, one that cannot be run with why, and none where there is no tool", () => {
    const run = vi.fn();
    const choices = toolChoices(TOOLS, false, run);
    expect(choices.map((choice) => [choice.label, choice.why])).toEqual([
      ["2倍化", null],
      ["背景を切り抜く", "ComfyUIにノードがありません"],
    ]);
    choices[0].run();
    expect(run).toHaveBeenCalledWith("upscale");
    expect(toolChoices([], false, run)).toEqual([]);
  });

  it("waits while a tool is asked, and for what is told to be missing first", () => {
    expect(toolChoices(TOOLS, true, vi.fn()).map((one) => one.why)).toEqual([
      "頼んでいます…",
      "頼んでいます…",
    ]);
    expect(toolChoices(TOOLS, true, vi.fn(), "絵を選んでください")[0].why).toBe(
      "絵を選んでください",
    );
  });
});

describe("finalChoices", () => {
  it("lists what is done with a picture drawn in four groups, the keys that do the same beside them", () => {
    const does = finalDoes();
    const choices = finalChoices(final("done"), "shelf", CAN, does);
    expect(names(choices)).toEqual([
      "拡大",
      "加工へ渡す",
      "一部を描き直す",
      "—",
      "アルバムに入れる",
      "ラベル…",
      "キャラクターへ足す",
      "—",
      "2倍化",
      "背景を切り抜く",
      "型・流れを当てる…",
      "—",
      "保存",
      "削除",
    ]);
    expect(
      choices
        .filter((one) => one.key !== undefined)
        .map((one) => [one.label, one.key]),
    ).toEqual([
      ["加工へ渡す", "a"],
      ["アルバムに入れる", "s"],
      ["ラベル…", "Shift+L"],
    ]);
    expect(named(choices, "削除")).toMatchObject({ danger: true, why: null });
    expect(new Set(choices.map((one) => one.mark)).size).toBe(choices.length);

    // each does what it says
    for (const [label, done] of [
      ["拡大", does.open],
      ["加工へ渡す", does.relay],
      ["一部を描き直す", does.inpaint],
      ["アルバムに入れる", does.album],
      ["ラベル…", does.label],
      ["キャラクターへ足す", does.bundle],
      ["型・流れを当てる…", does.apply],
      ["保存", does.save],
      ["削除", does.remove],
    ] as const) {
      named(choices, label).run();
      expect(done, label).toHaveBeenCalledTimes(1);
    }
    named(choices, "2倍化").run();
    expect(does.tool).toHaveBeenCalledWith("upscale");
  });

  it("tells why a part cannot be drawn again without the nodes, and a tool cannot be run", () => {
    const choices = finalChoices(
      final("done"),
      "shelf",
      { ...CAN, inpaint: false },
      finalDoes(),
    );
    expect(named(choices, "一部を描き直す").why).toBe(
      "ComfyUIに描き直しのノードがありません",
    );
    expect(named(choices, "背景を切り抜く").why).toBe(
      "ComfyUIにノードがありません",
    );
    expect(named(choices, "型・流れを当てる…").why ?? null).toBeNull();
  });

  it("takes one in the album out in the same place, and does not delete it while it is kept", () => {
    const choices = finalChoices(
      final("done", { album: true }),
      "shelf",
      CAN,
      finalDoes(),
    );
    expect(names(choices)).toContain("アルバムから外す");
    expect(names(choices)).not.toContain("アルバムに入れる");
    expect(named(choices, "削除").why).toBe("アルバムから外すと削除できます");
  });

  it("names the deleting of the album's pictures by where they go from", () => {
    const choices = finalChoices(final("done"), "album", CAN, finalDoes());
    expect(names(choices).slice(3, 7)).toEqual([
      "—",
      "アルバムから外す",
      "ラベル…",
      "キャラクターへ足す",
    ]);
    expect(names(choices).at(-1)).toBe("棚から削除");
    expect(named(choices, "棚から削除")).toMatchObject({
      danger: true,
      why: "アルバムから外すと削除できます",
    });
  });

  it("cancels one still to be drawn, and deletes one that failed or was cancelled, with nothing else but looking at it", () => {
    for (const state of ["waiting", "running"] as const) {
      const does = finalDoes();
      const choices = finalChoices(final(state), "shelf", CAN, does);
      expect(names(choices), state).toEqual(["拡大", "—", "取り消す"]);
      expect(named(choices, "取り消す").danger).toBe(true);
      named(choices, "取り消す").run();
      expect(does.cancel).toHaveBeenCalledTimes(1);
    }
    for (const state of ["failed", "cancelled"] as const) {
      expect(
        names(finalChoices(final(state), "shelf", CAN, finalDoes())),
        state,
      ).toEqual(["拡大", "—", "削除"]);
    }
  });

  it("leaves the tools out where the desk has none", () => {
    expect(
      names(
        finalChoices(
          final("done"),
          "shelf",
          { ...CAN, tools: [] },
          finalDoes(),
        ),
      ).slice(7, 10),
    ).toEqual(["—", "型・流れを当てる…", "—"]);
  });
});

describe("candidateChoices", () => {
  it("asks for the finished picture of a draft drawn, also again once it failed or was cancelled", () => {
    for (const mark of [null, "failed", "cancelled"] as const) {
      const does = candidateDoes();
      const choices = candidateChoices(candidate("done", mark), does);
      expect(names(choices), String(mark)).toEqual([
        "拡大",
        "本番出力",
        "条件を戻す",
      ]);
      named(choices, "本番出力").run();
      expect(does.askFinal).toHaveBeenCalledTimes(1);
    }
  });

  it("opens and saves the finished picture once it is drawn", () => {
    const does = candidateDoes();
    const choices = candidateChoices(candidate("done", "done"), does);
    expect(names(choices)).toEqual([
      "拡大",
      "本番を開く",
      "条件を戻す",
      "保存",
    ]);
    named(choices, "本番を開く").run();
    named(choices, "保存").run();
    named(choices, "条件を戻す").run();
    named(choices, "拡大").run();
    expect(does.openFinal).toHaveBeenCalledTimes(1);
    expect(does.save).toHaveBeenCalledTimes(1);
    expect(does.reuse).toHaveBeenCalledTimes(1);
    expect(does.open).toHaveBeenCalledTimes(1);
  });

  it("cancels the finished picture while it waits or is drawn", () => {
    for (const mark of ["waiting", "running"] as const) {
      const does = candidateDoes();
      const choices = candidateChoices(candidate("done", mark), does);
      expect(names(choices), mark).toEqual([
        "拡大",
        "本番を取り消す",
        "条件を戻す",
      ]);
      expect(named(choices, "本番を取り消す").danger).toBe(true);
      named(choices, "本番を取り消す").run();
      expect(does.cancelFinal).toHaveBeenCalledTimes(1);
    }
  });

  it("has nothing of a finished picture for a draft not drawn", () => {
    for (const state of [
      "waiting",
      "running",
      "failed",
      "cancelled",
    ] as const) {
      expect(
        names(candidateChoices(candidate(state), candidateDoes())),
        state,
      ).toEqual(["拡大", "条件を戻す"]);
    }
  });
});
