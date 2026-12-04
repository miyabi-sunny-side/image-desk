// What a finished picture of the shelf is, told in one place: its size and its kind, for one
// drawn from a gacha, one made by an edit and one brought alike.
import type { Final, FinalKind } from "./api";
import { WORKS } from "./tools";

/** The size of `final`: told of itself, else as it was asked to be drawn. */
export function sizeOf(final: Final): { width: number; height: number } {
  return {
    width: final.width ?? final.recipe?.settings.width ?? 1024,
    height: final.height ?? final.recipe?.settings.height ?? 1024,
  };
}

/** What `final` is, also as an older desk told of it. */
export function kindOf(final: Final): FinalKind {
  if (final.kind !== undefined) {
    return final.kind;
  }
  return final.recipe === null
    ? "import"
    : final.recipe.gacha === null
      ? "edit"
      : "gacha";
}

/** The name of each kind of picture of the shelf. */
export const KIND_NAMES: Record<FinalKind, string> = {
  gacha: "本番",
  edit: "加工",
  import: "取り込み",
};

/** The pictures chosen, in the order they were, with `id` chosen or let go of. */
export function toggled(ids: readonly number[], id: number): number[] {
  return ids.includes(id) ? ids.filter((one) => one !== id) : [...ids, id];
}

/** What `final` is called on the shelf: what a tool did, for a picture a tool made, else its
 * kind. */
export function nameOf(final: Final): string {
  const tool = final.recipe?.tool;
  return tool === undefined ? KIND_NAMES[kindOf(final)] : WORKS[tool].mark;
}
