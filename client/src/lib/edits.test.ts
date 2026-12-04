import { describe, expect, it } from "vitest";

import { added, moved, pictureTag, taken } from "./edits";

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
});
