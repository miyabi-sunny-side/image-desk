// What a prompt field does with what is written, apart from the field: the item being typed,
// a candidate put in its place, the weight of the item at the caret, where the list of the
// candidates opens, and the text sent cut into its items. The rules of writing are the server's
// (README, Prompts): items are separated by `,` and line breaks, `\(`, `\)`, `\,` and `\\` are
// written characters, `(x:w)` sets the weight of what it holds and `(x)` multiplies it by 1.1.

/** The item being typed: where it begins, where what was typed of it ends, and the typed. */
export interface Fragment {
  start: number;
  end: number;
  query: string;
}

/** An edit of a field: `insert` in place of `from`..`to`, the caret at `caret` after it. */
export interface Edit {
  from: number;
  to: number;
  insert: string;
  caret: number;
}

const ESCAPABLE = "(),\\";
/** What ends the word at the caret: a separator, a space, a bracket, a weight. */
const NOT_WORD = /[\s,:()\\]/;

/** Whether the character at `at` of `text` is written escaped, by the backslash before it. */
function escapes(text: string): boolean[] {
  const escaped = new Array<boolean>(text.length).fill(false);
  for (let at = 0; at < text.length; at += 1) {
    if (
      text[at] === "\\" &&
      at + 1 < text.length &&
      ESCAPABLE.includes(text[at + 1])
    ) {
      escaped[at + 1] = true;
      at += 1;
    }
  }
  return escaped;
}

/** Whether the character at `at` separates items. */
function separates(text: string, escaped: boolean[], at: number): boolean {
  return !escaped[at] && (text[at] === "," || text[at] === "\n");
}

/** The item being typed at `caret` of `text`, or null when nothing is typed of one. */
export function fragment(text: string, caret: number): Fragment | null {
  const escaped = escapes(text);
  let start = caret;
  while (start > 0 && !separates(text, escaped, start - 1)) {
    start -= 1;
  }
  while (
    start < caret &&
    (/\s/.test(text[start]) || (text[start] === "(" && !escaped[start]))
  ) {
    start += 1;
  }
  let end = caret;
  while (end < text.length && !NOT_WORD.test(text[end])) {
    end += 1;
  }
  const query = text.slice(start, caret).trimEnd();
  return query === "" ? null : { start, end, query };
}

/** The edit that puts `insert` in place of `typed`, the item typed in `text`, and leaves the
 * caret where the next item is written: past a separator that follows, or one written for it.
 * Where more of the item follows (a weight, a bracket), the caret stays right after it. */
export function confirmed(text: string, typed: Fragment, insert: string): Edit {
  const escaped = escapes(text);
  let next = typed.end;
  while (next < text.length && !separates(text, escaped, next)) {
    next += 1;
  }
  if (text.slice(typed.end, next).trim() !== "") {
    return {
      from: typed.start,
      to: typed.end,
      insert,
      caret: typed.start + insert.length,
    };
  }
  let to = next;
  if (text[next] === ",") {
    // the separator that follows, and the spaces after it, are written anew once
    to = next + 1;
    while (text[to] === " ") {
      to += 1;
    }
  }
  const written = `${insert}, `;
  return {
    from: typed.start,
    to,
    insert: written,
    caret: typed.start + written.length,
  };
}

/** The pairs of brackets of `text`, the one each opens with the one that closes it. */
function brackets(text: string, escaped: boolean[]): [number, number][] {
  const open: number[] = [];
  const pairs: [number, number][] = [];
  for (let at = 0; at < text.length; at += 1) {
    if (escaped[at]) {
      continue;
    }
    if (text[at] === "(") {
      open.push(at);
    } else if (text[at] === ")" && open.length > 0) {
      pairs.push([open.pop() as number, at]);
    }
  }
  return pairs;
}

/** The weight the brackets `open`..`close` end with (`:1.2`), with where its colon is. */
function explicit(
  text: string,
  escaped: boolean[],
  open: number,
  close: number,
): { weight: number; colon: number } | null {
  let depth = 0;
  let colon = -1;
  for (let at = open + 1; at < close; at += 1) {
    if (escaped[at]) {
      continue;
    }
    if (text[at] === "(") {
      depth += 1;
    } else if (text[at] === ")") {
      depth = Math.max(depth - 1, 0);
    } else if (text[at] === ":" && depth === 0) {
      colon = at;
    }
  }
  if (colon < 0) {
    return null;
  }
  const number = text.slice(colon + 1, close).trim();
  return /^[+-]?(\d+\.?\d*|\.\d+)$/.test(number)
    ? { weight: Number(number), colon }
    : null;
}

/** The least and the most weight, and the step the keys go by. */
const LEAST = 0.1;
const MOST = 3;
const STEP = 0.1;

/** `weight` on the grid of the step, within the least and the most. */
function stepped(weight: number, steps: number): number {
  const moved = Math.round((weight + steps * STEP) * 10) / 10;
  return Math.min(Math.max(moved, LEAST), MOST);
}

function written(weight: number): string {
  return String(Number(weight.toFixed(1)));
}

/** The edit that raises (`steps` > 0) or lowers the weight of the item at `caret` of `text` by
 * 0.1 a step, as `(x:w)`: of the brackets with a weight the caret is in or just after, else of
 * the item, whose `(x)` around it count 1.1 each. Back at 1 the brackets go. Null where there is
 * no item. */
export function reweighed(
  text: string,
  caret: number,
  steps: number,
): Edit | null {
  const escaped = escapes(text);
  const groups = brackets(text, escaped)
    // a caret just after the brackets is where the last step left it
    .filter(([open, close]) => open < caret && caret <= close + 1)
    .map(([open, close]) => ({
      open,
      close,
      weight: explicit(text, escaped, open, close),
    }))
    .filter((group) => group.weight !== null)
    .sort((a, b) => b.open - a.open);
  const group = groups[0];
  if (group !== undefined && group.weight !== null) {
    const raw = text.slice(group.open + 1, group.weight.colon);
    const inside = raw.trim();
    const from = group.open + 1 + (raw.length - raw.trimStart().length);
    const weight = stepped(group.weight.weight, steps);
    return rewritten(
      { from: group.open, to: group.close + 1 },
      { from, text: inside },
      weight,
      caret,
    );
  }
  let start = caret;
  while (start > 0 && !separates(text, escaped, start - 1)) {
    start -= 1;
  }
  let end = caret;
  while (end < text.length && !separates(text, escaped, end)) {
    end += 1;
  }
  while (start < end && /\s/.test(text[start])) {
    start += 1;
  }
  while (end > start && /\s/.test(text[end - 1])) {
    end -= 1;
  }
  let inside = text.slice(start, end);
  let from = start;
  if (inside === "") {
    return null;
  }
  // `(x)` around the whole item: 1.1 each
  let weight = 1;
  for (;;) {
    if (!inside.startsWith("(") || !inside.endsWith(")")) {
      break;
    }
    const local = escapes(inside);
    const whole = brackets(inside, local).some(
      ([open, close]) => open === 0 && close === inside.length - 1,
    );
    if (!whole) {
      break;
    }
    const given = explicit(inside, local, 0, inside.length - 1);
    const raw = inside.slice(1, given === null ? -1 : given.colon);
    from += 1 + raw.length - raw.trimStart().length;
    inside = raw.trim();
    if (given !== null) {
      weight *= given.weight;
      break;
    }
    weight *= 1.1;
  }
  if (inside === "") {
    return null;
  }
  return rewritten(
    { from: start, to: end },
    { from, text: inside },
    stepped(weight, steps),
    caret,
  );
}

/** The edit that writes `inner` (at `inner.from` of the text) with `weight` in place of what
 * `whole` spans, the caret kept on its letter of `inner`: before or after the whole when it was,
 * else at the end of `inner` when it was in what weighed it. */
function rewritten(
  whole: { from: number; to: number },
  inner: { from: number; text: string },
  weight: number,
  caret: number,
): Edit {
  const insert =
    weight === 1 ? inner.text : `(${inner.text}:${written(weight)})`;
  const opening = weight === 1 ? 0 : 1;
  let at: number;
  if (caret <= whole.from) {
    at = whole.from;
  } else if (caret >= whole.to) {
    at = whole.from + insert.length;
  } else {
    const within = Math.min(Math.max(caret - inner.from, 0), inner.text.length);
    at = whole.from + opening + within;
  }
  return { from: whole.from, to: whole.to, insert, caret: at };
}

/** Where the list of the candidates opens, and how high it may be: below the caret at `caret`
 * (its left, its top and the height of its line, in the window), within the window, above it
 * when below would leave the
 * window and above is roomier. */
export function placed(
  caret: { x: number; y: number; line: number },
  list: { width: number; height: number },
  window: { width: number; height: number },
): { left: number; top: number; above: boolean; height: number } {
  const margin = 8;
  const gap = 4;
  const left = Math.max(
    margin,
    Math.min(caret.x, window.width - margin - list.width),
  );
  const below = caret.y + caret.line + gap;
  const roomBelow = window.height - margin - below;
  const roomAbove = caret.y - gap - margin;
  if (list.height > roomBelow && roomAbove > roomBelow) {
    const height = Math.min(list.height, roomAbove);
    return { left, top: caret.y - gap - height, above: true, height };
  }
  return {
    left,
    top: below,
    above: false,
    height: Math.max(Math.min(list.height, roomBelow), 0),
  };
}

/** The text `sent` cut into the pieces of its items, each followed by `, ` or a line break, as
 * the server joins them; null when it cannot be told apart item by item. */
export function pieces(
  sent: string,
  items: readonly { break: boolean }[],
): string[] | null {
  if (items.length === 0) {
    return sent === "" ? [] : null;
  }
  const cut: string[] = [];
  let at = 0;
  for (let index = 0; index < items.length - 1; index += 1) {
    const separator = items[index].break ? "\n" : ", ";
    const found = sent.indexOf(separator, at);
    if (found < 0) {
      return null;
    }
    cut.push(sent.slice(at, found));
    at = found + separator.length;
  }
  const last = sent.slice(at);
  if (last.includes(", ") || last.includes("\n")) {
    return null;
  }
  cut.push(last);
  return cut;
}
