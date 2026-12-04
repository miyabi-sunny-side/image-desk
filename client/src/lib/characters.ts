// What a character holds of the shelf, told in one place: the pictures added to it.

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
