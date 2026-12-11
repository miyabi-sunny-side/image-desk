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
 * around it (`image N` for Ideogram 4.6, `<Picture N>` for other edit families). */
export function pictureTag(
  text: string,
  caret: number,
  n: number,
  family?: string | null,
): Edit {
  const tag = family === "ideogram-4.6" ? `image ${n}` : `<Picture ${n}>`;
  const before = caret > 0 && !/\s/.test(text[caret - 1]) ? " " : "";
  const after = caret < text.length && !/\s/.test(text[caret]) ? " " : "";
  const insert = `${before}${tag}${after}`;
  return { from: caret, to: caret, insert, caret: caret + insert.length };
}

/** Whether `text` is already a valid non-empty JSON object (Ideogram 4.6 direct JSON prompt). */
export function isStructuredJson(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed.startsWith("{")) {
    return false;
  }
  try {
    const parsed: unknown = JSON.parse(trimmed);
    return (
      typeof parsed === "object" &&
      parsed !== null &&
      !Array.isArray(parsed) &&
      Object.keys(parsed as Record<string, unknown>).length > 0
    );
  } catch {
    return false;
  }
}

/** What of a character's pictures goes into an edit: how many are added, were there already,
 * and are left for the model takes no more. */
export interface Bundled {
  added: number;
  already: number;
  left: number;
}

/** `inputs` with `bundle` added after them from its first, each once, up to `limit`. */
export function bundled(
  inputs: readonly number[],
  bundle: readonly number[],
  limit: number,
): Bundled & { inputs: number[] } {
  const all = [...inputs];
  const told = { added: 0, already: 0, left: 0 };
  for (const id of bundle) {
    if (all.includes(id)) {
      told.already += 1;
    } else if (all.length < limit) {
      all.push(id);
      told.added += 1;
    } else {
      told.left += 1;
    }
  }
  return { inputs: all, ...told };
}

/** How many of a character's `count` pictures go into an edit, as `bundled` tells it. */
export function fitting(count: number, told: Bundled): string {
  if (count === 0) {
    return "絵がありません";
  }
  const whole =
    told.added === count
      ? `${count}枚が入ります`
      : `${count}枚中${told.added}枚が入ります`;
  return told.already > 0
    ? `${whole}（${told.already}枚は入力にあります）`
    : whole;
}
