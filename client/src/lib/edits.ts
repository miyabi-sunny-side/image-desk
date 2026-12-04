// The pictures an edit is made from, in the order its instruction counts them, and the names
// the instruction gives them.
import type { Edit } from "./prompting";

/** `inputs` with `id` added at their end, unless the model takes no more (`limit`) or has it. */
export function added(
  inputs: readonly number[],
  id: number,
  limit: number,
): { inputs: number[]; refused: string | null } {
  if (limit <= 0) {
    return { inputs: [...inputs], refused: "このモデルは絵を取りません" };
  }
  if (inputs.includes(id)) {
    return { inputs: [...inputs], refused: "その絵はもう入力にあります" };
  }
  if (inputs.length >= limit) {
    return { inputs: [...inputs], refused: `このモデルは${limit}枚までです` };
  }
  return { inputs: [...inputs, id], refused: null };
}

/** `inputs` with the one at `index` moved `step` places, within their ends. */
export function moved(
  inputs: readonly number[],
  index: number,
  step: -1 | 1,
): number[] {
  const to = index + step;
  const all = [...inputs];
  if (to < 0 || to >= all.length) {
    return all;
  }
  [all[index], all[to]] = [all[to], all[index]];
  return all;
}

/** `inputs` without the one at `index`. */
export function taken(inputs: readonly number[], index: number): number[] {
  return inputs.filter((_, at) => at !== index);
}

/** The edit that writes the name of picture `n` at `caret` of `text`, apart from the words
 * around it. */
export function pictureTag(text: string, caret: number, n: number): Edit {
  const before = caret > 0 && !/\s/.test(text[caret - 1]) ? " " : "";
  const after = caret < text.length && !/\s/.test(text[caret]) ? " " : "";
  const insert = `${before}<Picture ${n}>${after}`;
  return { from: caret, to: caret, insert, caret: caret + insert.length };
}
