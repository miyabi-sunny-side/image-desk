// How the viewer of a finished picture lays it out in a window: beside what it was drawn from,
// or above it, whichever shows it larger; and how large. The numbers are those of the dialog
// (Modal.svelte, size "fit" and "full") and of the viewer (FinalViewer.svelte).

/** The widest the dialog is, and what it leaves of the window on its sides. */
const DIALOG = 1240;
const MARGINS = 32;
/** Its padding and border on both sides; below it, its head as well. */
const EDGES = 34;
const HEAD = 84;
/** The column of the controls and the conditions beside the picture, and the gap before it. */
const SIDE = 300 + 16;
/** The room the controls take above a picture, in two rows at most. */
const CONTROLS = 92;
/** The border of the frame of the picture, on both sides. */
const FRAME = 2;
/** The narrowest window the picture is put beside anything in. */
const BESIDE_FROM = 761;

export interface Layout {
  /** Whether the picture is beside what it was drawn from, or above it. */
  beside: boolean;
  /** The size it is shown at, fitted: at most its own. */
  width: number;
  height: number;
  /** The most its frame is high, as it is shown at its own size. */
  high: number;
}

/** The layout of a picture `width` by `height` in a window `innerWidth` by `innerHeight`. */
export function finalLayout(
  innerWidth: number,
  innerHeight: number,
  width: number,
  height: number,
): Layout {
  const content = Math.min(DIALOG, innerWidth - MARGINS) - EDGES;
  const tall = innerHeight * 0.8 - HEAD;
  const fit = (across: number, high: number) => ({
    scale: Math.min(across / width, high / height, 1),
    high: Math.floor(high),
  });
  const beside = fit(content - SIDE - FRAME, tall);
  const above = fit(content - FRAME, tall - CONTROLS);
  const chosen =
    innerWidth >= BESIDE_FROM && beside.scale >= above.scale ? beside : above;
  return {
    beside: chosen === beside,
    width: Math.round(width * chosen.scale),
    height: Math.round(height * chosen.scale),
    high: chosen.high,
  };
}
