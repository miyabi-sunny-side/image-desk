// What a finished picture of the shelf is, told in one place: its size and its kind, for one
// drawn from a gacha, one made by an edit and one brought alike.
import type { Final, FinalKind, Model } from "./api";
import { familyLabel } from "./models.svelte";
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
  gacha: "描画",
  edit: "加工",
  import: "取り込み",
};

/** The pictures chosen, in the order they were, with `id` chosen or let go of. */
export function toggled(ids: readonly number[], id: number): number[] {
  return ids.includes(id) ? ids.filter((one) => one !== id) : [...ids, id];
}

/** What `final` is called on the shelf: what a tool did, for a picture a tool made, inpaint or
 * img2img for strength-based SDXL edits, else its kind. */
export function nameOf(final: Final): string {
  const tool = final.recipe?.tool;
  if (tool !== undefined) {
    if (tool === "upscale" && final.recipe?.tool_options?.scale === 4) {
      return "4倍";
    }
    return WORKS[tool].mark;
  }
  const kind = kindOf(final);
  if (kind === "edit" && final.recipe?.strength !== undefined) {
    return final.recipe.masked === false ? "差分" : "描き直し";
  }
  return KIND_NAMES[kind];
}

/** The model an edit was made with, by the name `models` give it (else its family's, else its
 * id), so that the pictures several models made of one edit are told apart; null for a picture
 * not edited by a model. */
export function madeWith(
  final: Final,
  models: readonly Pick<Model, "id" | "name">[],
): string | null {
  const recipe = final.recipe;
  if (
    kindOf(final) !== "edit" ||
    recipe === null ||
    recipe.tool !== undefined
  ) {
    return null;
  }
  return (
    models.find((model) => model.id === recipe.model)?.name ??
    (recipe.family === null ? recipe.model : familyLabel(recipe.family))
  );
}

/** What the cell of `final` is marked with: its name, and the model an edit was made with. */
export function markOf(
  final: Final,
  models: readonly Pick<Model, "id" | "name">[],
): string {
  const made = madeWith(final, models);
  return made === null ? nameOf(final) : `${nameOf(final)}・${made}`;
}
