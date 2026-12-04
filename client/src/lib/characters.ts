// What a character holds of the shelf, told in one place: the pictures added to it, and who
// holds a picture the shelf is asked to let go of.
import type { Character } from "./api";

/** A picture as a character is given it: of the shelf, with its role. */
export interface Picked {
  id: number;
  role: string;
}

/** `pictures` with `ids` added at their end, each once; those it held already are counted. */
export function appended(
  pictures: readonly Picked[],
  ids: readonly number[],
): { pictures: Picked[]; added: number; already: number } {
  // only what a character is given of each: what it tells of them besides is refused
  const all = pictures.map(({ id, role }) => ({ id, role }));
  let added = 0;
  let already = 0;
  for (const id of new Set(ids)) {
    if (all.some((picture) => picture.id === id)) {
      already += 1;
    } else {
      all.push({ id, role: "" });
      added += 1;
    }
  }
  return { pictures: all, added, already };
}

/** The names of the characters of `characters` that hold picture `id`. */
export function holders(
  characters: readonly Character[],
  id: number,
): string[] {
  return characters
    .filter((character) =>
      character.pictures.some((picture) => picture.id === id),
    )
    .map((character) => character.name);
}

/** Why a picture `names` hold is not deleted, and how it can be. */
export function heldBy(names: readonly string[]): string {
  const named = names.map((name) => `「${name}」`).join("");
  return `キャラクター${named}が使っているので消せません。キャラクターから外すと消せます`;
}
