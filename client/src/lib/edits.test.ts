import { describe, expect, it } from "vitest";

import {
  added,
  bundled,
  fitting,
  isStructuredJson,
  moved,
  pictureTag,
  taken,
} from "./edits";

describe("the pictures of an edit", () => {
  it("are added in order, up to what the model takes, each once", () => {
    expect(added([], 5, 2)).toEqual({ inputs: [5], refused: null });
    expect(added([5], 7, 2)).toEqual({ inputs: [5, 7], refused: null });
    expect(added([5, 7], 9, 2)).toEqual({
      inputs: [5, 7],
      refused: "このモデルは2枚までです",
    });
    expect(added([5, 7], 5, 4)).toEqual({
      inputs: [5, 7],
      refused: "その絵はもう入力にあります",
    });
    expect(added([], 5, 0).refused).toBe("このモデルは絵を取りません");
  });

  it("move one place either way, not past the ends, and are taken off", () => {
    expect(moved([1, 2, 3], 2, -1)).toEqual([1, 3, 2]);
    expect(moved([1, 2, 3], 0, 1)).toEqual([2, 1, 3]);
    expect(moved([1, 2, 3], 0, -1)).toEqual([1, 2, 3]);
    expect(moved([1, 2, 3], 2, 1)).toEqual([1, 2, 3]);
    expect(taken([1, 2, 3], 1)).toEqual([1, 3]);
  });
});

describe("the name of a picture in the instruction", () => {
  const at = (written: string, n: number) => {
    const caret = written.indexOf("|");
    const text = written.replace("|", "");
    const edit = pictureTag(text, caret, n);
    return (
      (text.slice(0, edit.from) + edit.insert + text.slice(edit.to)).slice(
        0,
        edit.caret,
      ) +
      "|" +
      (text.slice(0, edit.from) + edit.insert + text.slice(edit.to)).slice(
        edit.caret,
      )
    );
  };

  it("goes in at the caret, apart from the words around it", () => {
    expect(at("|", 1)).toBe("<Picture 1>|");
    expect(at("put the bike of|", 2)).toBe("put the bike of <Picture 2>|");
    expect(at("in front of | please", 1)).toBe(
      "in front of <Picture 1>| please",
    );
    expect(at("in|to", 1)).toBe("in <Picture 1> |to");
  });

  it("writes plain image N tags for Ideogram 4.6 and detects structured JSON prompts", () => {
    const e1 = pictureTag("", 0, 1, "ideogram-4.6");
    expect(e1.insert).toBe("image 1");
    const e2 = pictureTag("replace", 7, 2, "ideogram-4.6");
    expect(e2.insert).toBe(" image 2");
    expect(
      isStructuredJson(
        '{"instruction_caption":{"high_level_instruction":"change sky"}}',
      ),
    ).toBe(true);
    expect(isStructuredJson("{}")).toBe(false);
    expect(isStructuredJson("[1,2]")).toBe(false);
    expect(isStructuredJson("image 1の空を夜にして")).toBe(false);
  });
});

describe("the pictures of a character put into an edit", () => {
  it("go after the pictures, from the first, each once, up to what the model takes", () => {
    expect(bundled([], [4, 5, 6], 16)).toEqual({
      inputs: [4, 5, 6],
      added: 3,
      already: 0,
      left: 0,
    });
    expect(bundled([9], [4, 5, 6], 3)).toEqual({
      inputs: [9, 4, 5],
      added: 2,
      already: 0,
      left: 1,
    });
    expect(bundled([5], [4, 5, 6], 16)).toEqual({
      inputs: [5, 4, 6],
      added: 2,
      already: 1,
      left: 0,
    });
    expect(bundled([], [4, 5], 0)).toEqual({
      inputs: [],
      added: 0,
      already: 0,
      left: 2,
    });
  });

  it("tell how many of them go in", () => {
    expect(fitting(3, { added: 3, already: 0, left: 0 })).toBe("3枚が入ります");
    expect(fitting(11, { added: 9, already: 0, left: 2 })).toBe(
      "11枚中9枚が入ります",
    );
    expect(fitting(3, { added: 1, already: 2, left: 0 })).toBe(
      "3枚中1枚が入ります（2枚は入力にあります）",
    );
    expect(fitting(0, { added: 0, already: 0, left: 0 })).toBe(
      "絵がありません",
    );
  });
});
