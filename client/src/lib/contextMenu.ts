// The menu that opens on a picture: where it is asked for, and where it lies in the window.

/** A place in the window. */
export interface Point {
  x: number;
  y: number;
}

/** What of an event tells whether it asks for the menu of a picture. */
export interface Asking {
  type: string;
  shiftKey: boolean;
  ctrlKey?: boolean;
  metaKey?: boolean;
  altKey?: boolean;
  isComposing?: boolean;
  key?: string;
  clientX?: number;
  clientY?: number;
}

/** Where the menu of a picture opens for `event` on its cell, which lies where `box` tells: at
 * the pointer that asked for it, or for the keys (the menu key, Shift+F10) at the middle of the
 * cell. Null for any other key, for keys with Ctrl/Alt/Meta or while composing, and for a
 * pointer with Shift, which leaves the browser its own menu. */
export function menuPoint(
  event: Asking,
  box: () => { left: number; top: number; width: number; height: number },
): Point | null {
  if (event.type === "contextmenu") {
    return event.shiftKey
      ? null
      : { x: event.clientX ?? 0, y: event.clientY ?? 0 };
  }
  if (
    event.isComposing ||
    event.ctrlKey ||
    event.metaKey ||
    event.altKey ||
    (event.key !== "ContextMenu" && !(event.key === "F10" && event.shiftKey))
  ) {
    return null;
  }
  const { left, top, width, height } = box();
  return { x: left + width / 2, y: top + height / 2 };
}

/** Where a menu `menuW` by `menuH` lies when asked for at (`x`, `y`) in a window `viewW` by
 * `viewH`, `pad` kept clear at each edge: right of and below the point; left of it or above
 * it where it would pass that edge; and where neither side has the room, within the window,
 * no higher than `maxHeight`, to scroll within. */
export function placeMenu(
  x: number,
  y: number,
  menuW: number,
  menuH: number,
  viewW: number,
  viewH: number,
  pad = 8,
): { left: number; top: number; maxHeight: number } {
  const along = (at: number, size: number, view: number): number => {
    if (at + size <= view - pad) {
      return Math.max(pad, at);
    }
    if (at - size >= pad) {
      return at - size;
    }
    return Math.max(pad, view - pad - size);
  };
  const maxHeight = Math.max(0, viewH - 2 * pad);
  return {
    left: along(x, menuW, viewW),
    top: along(y, Math.min(menuH, maxHeight), viewH),
    maxHeight,
  };
}
