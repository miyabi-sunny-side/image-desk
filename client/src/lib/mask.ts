// The mask of an inpaint, as the strokes painted over the picture make it: in the picture's own
// pixels, whatever size it is shown at. Each hand (pressed until let go) is one stroke, which
// the undo takes back whole. The mask sent has its edges blurred inward, never past what is
// painted, so that what is drawn again blends in where it meets the picture.

export interface Point {
  x: number;
  y: number;
}

/** What one hand did: painted or erased along its points, or cleared all. */
export type Stroke =
  | { kind: "paint" | "erase"; radius: number; points: Point[] }
  | { kind: "clear" };

/** The mask `strokes` paint over a picture of `width` by `height`: 1 where painted, 0
 * elsewhere. A stroke paints every pixel within its radius of the line through its points, so
 * a hand moved fast still paints a line. */
export function rasterized(
  strokes: readonly Stroke[],
  width: number,
  height: number,
): Uint8Array {
  const mask = new Uint8Array(width * height);
  for (const stroke of strokes) {
    if (stroke.kind === "clear") {
      mask.fill(0);
      continue;
    }
    const value = stroke.kind === "paint" ? 1 : 0;
    const { points, radius } = stroke;
    for (let at = 0; at < points.length; at += 1) {
      segment(
        mask,
        width,
        height,
        points[Math.max(at - 1, 0)],
        points[at],
        radius,
        value,
      );
    }
  }
  return mask;
}

/** Sets `value` on every pixel within `radius` of the segment from `from` to `to`. */
function segment(
  mask: Uint8Array,
  width: number,
  height: number,
  from: Point,
  to: Point,
  radius: number,
  value: number,
) {
  const left = Math.max(Math.floor(Math.min(from.x, to.x) - radius), 0);
  const right = Math.min(Math.ceil(Math.max(from.x, to.x) + radius), width - 1);
  const top = Math.max(Math.floor(Math.min(from.y, to.y) - radius), 0);
  const bottom = Math.min(
    Math.ceil(Math.max(from.y, to.y) + radius),
    height - 1,
  );
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const long = dx * dx + dy * dy;
  const reach = radius * radius;
  for (let y = top; y <= bottom; y += 1) {
    for (let x = left; x <= right; x += 1) {
      // the pixel's centre, to the nearest point of the segment
      const px = x + 0.5;
      const py = y + 0.5;
      const t =
        long === 0
          ? 0
          : Math.min(
              Math.max(((px - from.x) * dx + (py - from.y) * dy) / long, 0),
              1,
            );
      const ex = px - (from.x + t * dx);
      const ey = py - (from.y + t * dy);
      if (ex * ex + ey * ey <= reach) {
        mask[y * width + x] = value;
      }
    }
  }
}

/** How much of the mask is painted: none, some, or all of the picture. */
export function coverage(mask: Uint8Array): "none" | "some" | "all" {
  let painted = 0;
  for (const value of mask) {
    painted += value;
  }
  return painted === 0 ? "none" : painted === mask.length ? "all" : "some";
}

/** How wide the edges blur when nothing else is told: a share of the picture's shorter side. */
export function featherOf(width: number, height: number): number {
  return Math.max(2, Math.round(Math.min(width, height) * 0.015));
}

/** `mask` with its edges blurred `feather` pixels inward: 0 at the edge of what is painted,
 * rising to 1 within it, and 0 outside it, as before. */
export function feathered(
  mask: Uint8Array,
  width: number,
  height: number,
  feather: number,
): Float32Array {
  const out = new Float32Array(mask.length);
  if (feather <= 0) {
    for (let at = 0; at < mask.length; at += 1) {
      out[at] = mask[at];
    }
    return out;
  }
  const blurred = boxBlur(mask, width, height, feather);
  for (let at = 0; at < mask.length; at += 1) {
    // a box blur is a half at the edge: twice it, less one, is 0 there and 1 a radius in
    out[at] =
      mask[at] === 0 ? 0 : Math.min(Math.max(2 * blurred[at] - 1, 0), 1);
  }
  return out;
}

/** The mean of the box of `radius` around each pixel, the picture's edge counting as
 * unpainted. */
function boxBlur(
  mask: Uint8Array,
  width: number,
  height: number,
  radius: number,
): Float32Array {
  const across = new Float32Array(mask.length);
  const side = 2 * radius + 1;
  for (let y = 0; y < height; y += 1) {
    let sum = 0;
    for (let x = -radius; x <= radius; x += 1) {
      sum += x >= 0 && x < width ? mask[y * width + x] : 0;
    }
    for (let x = 0; x < width; x += 1) {
      across[y * width + x] = sum / side;
      const out = x - radius;
      const into = x + radius + 1;
      sum -= out >= 0 ? mask[y * width + out] : 0;
      sum += into < width ? mask[y * width + into] : 0;
    }
  }
  const down = new Float32Array(mask.length);
  for (let x = 0; x < width; x += 1) {
    let sum = 0;
    for (let y = -radius; y <= radius; y += 1) {
      sum += y >= 0 && y < height ? across[y * width + x] : 0;
    }
    for (let y = 0; y < height; y += 1) {
      down[y * width + x] = sum / side;
      const out = y - radius;
      const into = y + radius + 1;
      sum -= out >= 0 ? across[out * width + x] : 0;
      sum += into < height ? across[into * width + x] : 0;
    }
  }
  return down;
}

/** The strokes and what the undo took back: a new stroke lets go of what could be done again. */
export interface Hands {
  done: Stroke[];
  undone: Stroke[];
}

export function stroked(hands: Hands, stroke: Stroke): Hands {
  return { done: [...hands.done, stroke], undone: [] };
}

export function undone(hands: Hands): Hands {
  const last = hands.done.at(-1);
  return last === undefined
    ? hands
    : { done: hands.done.slice(0, -1), undone: [...hands.undone, last] };
}

export function redone(hands: Hands): Hands {
  const last = hands.undone.at(-1);
  return last === undefined
    ? hands
    : { done: [...hands.done, last], undone: hands.undone.slice(0, -1) };
}

/** The mask as a PNG data URL: white where `alpha` paints, as much as it paints. */
export function maskPng(
  alpha: Float32Array,
  width: number,
  height: number,
): string {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (context === null) {
    throw new Error("the mask cannot be drawn here");
  }
  const image = context.createImageData(width, height);
  for (let at = 0; at < alpha.length; at += 1) {
    const value = Math.round(alpha[at] * 255);
    image.data[at * 4] = value;
    image.data[at * 4 + 1] = value;
    image.data[at * 4 + 2] = value;
    image.data[at * 4 + 3] = 255;
  }
  context.putImageData(image, 0, 0);
  return canvas.toDataURL("image/png");
}

/** Why a mask `painted` so, with what is drawn there `prompt`, cannot be asked with yet. */
export function withheld(
  painted: "none" | "some" | "all",
  prompt: string,
): string | null {
  if (painted === "none") {
    return "塗った所がありません。描き直す所を塗ってください";
  }
  if (painted === "all") {
    return "絵の全部を塗ると描き直せません。全体を変えるなら加工を使ってください";
  }
  return prompt.trim() === "" ? "描くものを入力してください" : null;
}
