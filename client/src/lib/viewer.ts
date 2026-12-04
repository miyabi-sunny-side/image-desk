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
/** The room the controls take above a picture, with the gap below them: two rows, at least. */
const CONTROLS = 92;
/** The border of the frame of the picture, on both sides. */
const FRAME = 2;
/** The narrowest window the picture is put beside anything in. */
const BESIDE_FROM = 761;
/** How much larger a picture above its conditions is to be, for them to go below it and the
 * dialog to scroll to them. */
const ABOVE_GAIN = 1.15;

export interface Layout {
  /** Whether the picture is beside what it was drawn from, or above it. */
  beside: boolean;
  /** The size it is shown at, fitted, in whole pixels: at most its own. */
  width: number;
  height: number;
  /** The most its frame is high, as it is shown at its own size. */
  high: number;
}

/** The layout of a picture `width` by `height` in a window `innerWidth` by `innerHeight`, under
 * controls that take `controls` above it, as they are laid out (two rows when not told). */
export function finalLayout(
  innerWidth: number,
  innerHeight: number,
  width: number,
  height: number,
  controls = CONTROLS,
): Layout {
  const content = Math.min(DIALOG, innerWidth - MARGINS) - EDGES;
  const tall = innerHeight * 0.8 - HEAD;
  const fit = (across: number, room: number) => {
    const high = Math.floor(room);
    return { scale: Math.min(across / width, high / height, 1), high };
  };
  const beside = fit(content - SIDE - FRAME, tall);
  const above = fit(content - FRAME, tall - Math.max(controls, CONTROLS));
  const chosen =
    innerWidth >= BESIDE_FROM && beside.scale * ABOVE_GAIN >= above.scale
      ? beside
      : above;
  // down to whole pixels: a picture a fraction too high would have the dialog scroll
  const shown = Math.floor(width * chosen.scale);
  return {
    beside: chosen === beside,
    width: shown,
    height: Math.floor((shown * height) / width),
    high: chosen.high,
  };
}
