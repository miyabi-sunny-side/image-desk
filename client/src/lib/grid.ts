// Moving among the cells of grids that follow one another down the page (the candidates of
// each gacha), as the keys move: a row up or down keeps the column, and the ends of one grid
// lead into the next.

/** A cell: the grid it lies in, and its place in it. */
export interface At {
  gacha: number;
  index: number;
}

export type Way = "left" | "right" | "up" | "down";

/** The cell the key `way` moves to from `at`, among grids of `sizes` cells laid out in rows of
 * `columns` (none: one row). At the ends of the whole it stays. */
export function moved(
  sizes: readonly number[],
  columns: number,
  at: At,
  way: Way,
): At {
  const size = sizes[at.gacha] ?? 0;
  const perRow = columns > 0 ? columns : Number.POSITIVE_INFINITY;
  const column = at.index % perRow;
  const lastRow = (count: number) =>
    Number.isFinite(perRow) ? Math.floor((count - 1) / perRow) * perRow : 0;
  // the grid before or after `gacha` that has cells, if any
  const beside = (gacha: number, step: -1 | 1): number | null => {
    for (
      let next = gacha + step;
      next >= 0 && next < sizes.length;
      next += step
    ) {
      if (sizes[next] > 0) {
        return next;
      }
    }
    return null;
  };
  switch (way) {
    case "left": {
      if (at.index > 0) {
        return { gacha: at.gacha, index: at.index - 1 };
      }
      const before = beside(at.gacha, -1);
      return before === null ? at : { gacha: before, index: sizes[before] - 1 };
    }
    case "right": {
      if (at.index < size - 1) {
        return { gacha: at.gacha, index: at.index + 1 };
      }
      const after = beside(at.gacha, 1);
      return after === null ? at : { gacha: after, index: 0 };
    }
    case "up": {
      if (at.index - perRow >= 0) {
        return { gacha: at.gacha, index: at.index - perRow };
      }
      const before = beside(at.gacha, -1);
      if (before === null) {
        return at;
      }
      const count = sizes[before];
      return {
        gacha: before,
        index: Math.min(lastRow(count) + column, count - 1),
      };
    }
    case "down": {
      if (at.index + perRow < size) {
        return { gacha: at.gacha, index: at.index + perRow };
      }
      if (at.index < lastRow(size)) {
        // the row below is short of this column
        return { gacha: at.gacha, index: size - 1 };
      }
      const after = beside(at.gacha, 1);
      return after === null
        ? at
        : { gacha: after, index: Math.min(column, sizes[after] - 1) };
    }
  }
}
