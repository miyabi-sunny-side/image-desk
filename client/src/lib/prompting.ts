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
 * no item. A LoRA's item has its strength stepped instead, from `strengthOf` its name when none
 * is written. */
export function reweighed(
  text: string,
  caret: number,
  steps: number,
  strengthOf: (name: string) => number = () => 1,
): Edit | null {
  const lora = restrengthed(text, caret, steps, strengthOf);
  if (lora !== undefined) {
    return lora;
  }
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

/** An item of a prompt: where it lies, trimmed, and what is written. */
export interface Item {
  start: number;
  end: number;
  text: string;
}

/** The items of `text` between its separators (unescaped commas, line breaks, and top-level
 * `<lora:...>` items), trimmed; the blank ones are left out. */
export function items(text: string): Item[] {
  const written = toWritten(text);
  const found: Item[] = [];
  let from = 0;
  let depth = 0;

  const pushSlice = (rawStart: number, rawEnd: number) => {
    let start = rawStart;
    let end = rawEnd;
    while (start < end && /\s/.test(text[start])) {
      start += 1;
    }
    while (end > start && /\s/.test(text[end - 1])) {
      end -= 1;
    }
    if (end > start) {
      found.push({ start, end, text: text.slice(start, end) });
    }
  };

  for (let at = 0; at < written.length;) {
    const { ch, escaped } = written[at];
    if (!escaped && (ch === "," || ch === "\n")) {
      pushSlice(from, written[at].from);
      from = written[at].to;
      depth = 0;
      at += 1;
      continue;
    }
    if (!escaped && ch === "(") {
      depth += 1;
      at += 1;
      continue;
    }
    if (!escaped && ch === ")") {
      depth = Math.max(depth - 1, 0);
      at += 1;
      continue;
    }
    if (!escaped && depth === 0 && ch === "<") {
      const lora = loraAt(written, at, written.length);
      if (lora !== null) {
        pushSlice(from, written[at].from);
        const start = written[at].from;
        const end = written[lora.end].to;
        found.push({ start, end, text: text.slice(start, end) });
        from = end;
        at = lora.end + 1;
        continue;
      }
    }
    at += 1;
  }
  pushSlice(from, text.length);
  return found;
}

/** The tag an item written as `text` names: without the brackets that weigh it, its escapes or
 * its case, its words joined by `_` as the dictionary names them. */
export function tagOf(text: string): string {
  let inner = text.trim();
  while (inner.startsWith("(") && inner.endsWith(")")) {
    const local = escapes(inner);
    const whole = brackets(inner, local).some(
      ([open, close]) => open === 0 && close === inner.length - 1,
    );
    if (!whole) {
      break;
    }
    const given = explicit(inner, local, 0, inner.length - 1);
    inner = inner.slice(1, given === null ? -1 : given.colon).trim();
  }
  return inner
    .replace(/\\([(),\\])/g, "$1")
    .toLowerCase()
    .replace(/\s+/g, "_");
}

/** The tags the non-LoRA items of `text` name. */
export function names(text: string): Set<string> {
  const found = new Set<string>();
  for (const raw of parseRaw(text)) {
    if (raw.lora === null) {
      found.add(raw.text.toLowerCase().replace(/\s+/g, "_"));
    }
  }
  return found;
}

/** The edit that adds `insert` as an item of its own at `caret` of `text`: where an item begins,
 * with a comma to go on from, or after the item the caret is in, never into it. The caret goes
 * after what is added, so that the next goes after it. */
export function added(text: string, caret: number, insert: string): Edit {
  const escaped = escapes(text);
  let start = caret;
  while (start > 0 && !separates(text, escaped, start - 1)) {
    start -= 1;
  }
  let end = caret;
  while (end < text.length && !separates(text, escaped, end)) {
    end += 1;
  }
  // a separator follows the item the caret is in
  const followed = end < text.length;
  if (text.slice(start, caret).trim() === "") {
    const lead = caret > 0 && text[caret - 1] === "," ? " " : "";
    const rest = text.slice(caret, end).trim();
    const tail = rest !== "" || !followed ? ", " : "";
    const written = `${lead}${insert}${tail}`;
    return {
      from: caret,
      to: caret,
      insert: written,
      caret: caret + written.length,
    };
  }
  let last = end;
  while (last > start && /\s/.test(text[last - 1])) {
    last -= 1;
  }
  const written = `, ${insert}${followed ? "" : ", "}`;
  return {
    from: last,
    to: last,
    insert: written,
    caret: last + written.length,
  };
}

/** The edit that takes the first item naming tag `name` out of `text`, with the comma after
 * it, else the one before it; null where no item names it. */
export function removed(text: string, name: string): Edit | null {
  const item = items(text).find((one) => tagOf(one.text) === name);
  return item === undefined ? null : cut(text, item.start, item.end);
}

/** Maximum bracket depth that weighs items, matching backend `prompt::DEEPEST`. */
const DEEPEST = 32;
const LORA_OPENING = "<lora:";

interface WrittenChar {
  ch: string;
  escaped: boolean;
  from: number;
  to: number;
}

interface RawItem {
  text: string;
  weight: number;
  lora: ParsedLora | null;
}

function toWritten(text: string): WrittenChar[] {
  const out: WrittenChar[] = [];
  for (let i = 0; i < text.length;) {
    if (
      text[i] === "\\" &&
      i + 1 < text.length &&
      ESCAPABLE.includes(text[i + 1])
    ) {
      out.push({ ch: text[i + 1], escaped: true, from: i, to: i + 2 });
      i += 2;
    } else {
      out.push({ ch: text[i], escaped: false, from: i, to: i + 1 });
      i += 1;
    }
  }
  return out;
}

function closingsOf(written: readonly WrittenChar[]): (number | null)[] {
  const closings = new Array<number | null>(written.length).fill(null);
  const open: number[] = [];
  for (let at = 0; at < written.length; at += 1) {
    const { ch, escaped } = written[at];
    if (!escaped && ch === "(") {
      open.push(at);
    } else if (!escaped && ch === ")" && open.length > 0) {
      closings[open.pop() as number] = at;
    }
  }
  return closings;
}

/** Parses a number written with digits and a decimal point alone, matching `prompt::number_of`. */
function numberOf(text: string): number | null {
  const trimmed = text.trim();
  if (!/^[+-]?(?:\d+\.?\d*|\.\d+)$/.test(trimmed)) {
    return null;
  }
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : null;
}

function explicitWritten(
  written: readonly WrittenChar[],
  start: number,
  end: number,
): { weight: number; colon: number } | null {
  let depth = 0;
  let colon = -1;
  for (let at = start; at < end; at += 1) {
    const { ch, escaped } = written[at];
    if (!escaped && ch === "(") {
      depth += 1;
    } else if (!escaped && ch === ")") {
      depth = Math.max(depth - 1, 0);
    } else if (!escaped && ch === ":" && depth === 0) {
      colon = at;
    }
  }
  if (colon < 0) {
    return null;
  }
  let number = "";
  for (let at = colon + 1; at < end; at += 1) {
    number += written[at].ch;
  }
  const weight = numberOf(number);
  return weight === null ? null : { weight, colon: colon - start };
}

function blankUntilSeparator(
  written: readonly WrittenChar[],
  start: number,
  end: number,
): boolean {
  for (let at = start; at < end; at += 1) {
    const { ch, escaped } = written[at];
    if (!escaped && (ch === "," || ch === "\n")) {
      break;
    }
    if (escaped || !/\s/.test(ch)) {
      return false;
    }
  }
  return true;
}

/** Parses `<lora:name[:strength]>` starting at `open` within `written[..limit]`, matching
 * backend `prompt::lora_at`. */
function loraAt(
  written: readonly WrittenChar[],
  open: number,
  limit: number,
): { name: string; strength: number | null; end: number } | null {
  if (open + LORA_OPENING.length > limit) {
    return null;
  }
  let begins = "";
  for (let i = 0; i < LORA_OPENING.length; i += 1) {
    begins += written[open + i].ch.toLowerCase();
  }
  if (begins !== LORA_OPENING) {
    return null;
  }
  const from = open + LORA_OPENING.length;
  let end = -1;
  for (let i = from; i < limit; i += 1) {
    const { ch, escaped } = written[i];
    if (!escaped && (ch === ">" || ch === "<" || ch === "," || ch === "\n")) {
      end = i;
      break;
    }
  }
  if (end < 0 || written[end].ch !== ">") {
    return null;
  }
  let inside = "";
  for (let i = from; i < end; i += 1) {
    inside += written[i].ch;
  }
  const lastColon = inside.lastIndexOf(":");
  let rawName = inside;
  let strength: number | null = null;
  if (lastColon >= 0) {
    const parsed = numberOf(inside.slice(lastColon + 1));
    if (parsed !== null) {
      rawName = inside.slice(0, lastColon);
      strength = parsed;
    }
  }
  const name = rawName.trim();
  if (name === "" || /\s/.test(name)) {
    return null;
  }
  return { name, strength, end };
}

function walkRaw(
  written: readonly WrittenChar[],
  closings: readonly (number | null)[],
  start: number,
  end: number,
  weight: number,
  depth: number,
  out: RawItem[],
): void {
  let item = "";
  let filled = false;
  let at = start;
  const finish = () => {
    const trimmed = item.trim();
    if (trimmed !== "") {
      out.push({ text: trimmed, weight, lora: null });
    }
    item = "";
    filled = false;
  };
  while (at < end) {
    const { ch, escaped } = written[at];
    if (escaped) {
      item += ch;
      filled = true;
      at += 1;
      continue;
    }
    if (ch === "," || ch === "\n") {
      finish();
      at += 1;
      continue;
    }
    if (ch === "<") {
      const found = loraAt(written, at, end);
      if (found !== null) {
        finish();
        let text = "";
        for (let i = at; i <= found.end; i += 1) {
          text += written[i].ch;
        }
        out.push({
          text,
          weight,
          lora: {
            name: found.name,
            strength: found.strength,
            start: written[at].from,
            end: written[found.end].to,
          },
        });
        at = found.end + 1;
        continue;
      }
    }
    if (ch === "(") {
      const close = depth < DEEPEST ? closings[at] : null;
      if (close !== null && close < end) {
        const given = explicitWritten(written, at + 1, close);
        if (given !== null) {
          finish();
          walkRaw(
            written,
            closings,
            at + 1,
            at + 1 + given.colon,
            given.weight,
            depth + 1,
            out,
          );
          at = close + 1;
          continue;
        }
        if (!filled && blankUntilSeparator(written, close + 1, end)) {
          walkRaw(
            written,
            closings,
            at + 1,
            close,
            weight * 1.1,
            depth + 1,
            out,
          );
          at = close + 1;
          continue;
        }
      }
      item += "(";
      filled = true;
      at += 1;
      continue;
    }
    item += ch;
    if (!/\s/.test(ch)) {
      filled = true;
    }
    at += 1;
  }
  finish();
}

function parseRaw(text: string): RawItem[] {
  const written = toWritten(text);
  const closings = closingsOf(written);
  const out: RawItem[] = [];
  walkRaw(written, closings, 0, written.length, 1, 0, out);
  return out;
}

/** Escapes `text` so it parses as a single unweighted non-LoRA item, matching `prompt::quote`. */
export function quoteItem(text: string): string {
  const parsed = parseRaw(text);
  if (
    parsed.length === 1 &&
    parsed[0].lora === null &&
    parsed[0].weight === 1 &&
    parsed[0].text === text
  ) {
    return text;
  }
  return text.replace(/[(),\\]/g, "\\$&");
}

/** Extracts the server-quoted trigger items from a LoRA's `insert` string. */
export function loraTriggers(lora: { insert: string }): string[] {
  const all = items(lora.insert);
  if (all.length === 0) {
    return [];
  }
  const start = loraOf(all[0].text) !== null ? 1 : 0;
  return all.slice(start).map((item) => item.text);
}

/** The LoRA an item written as `text` names, and the strength written, if one is. */
export function loraOf(
  text: string,
): { name: string; strength: number | null } | null {
  const trimmed = text.trim();
  if (trimmed === "") {
    return null;
  }
  const written = toWritten(trimmed);
  const found = loraAt(written, 0, written.length);
  if (found === null || found.end !== written.length - 1) {
    return null;
  }
  return { name: found.name, strength: found.strength };
}

/** The lowercased names of the LoRAs referenced in `text`. */
export function lorasIn(text: string): Set<string> {
  return new Set(parseLoras(text).map((lora) => lora.name.toLowerCase()));
}

/** How far the strength of a LoRA goes either way. */
const STRENGTH_MOST = 5;

/** The edit that steps the strength of the LoRA whose item `caret` is in or just after by 0.1
 * a step, within -5 and 5, from `strengthOf` its name when none is written; undefined where the
 * caret is in no LoRA's item. The caret stays on its letter of the name, else goes after it. */
function restrengthed(
  text: string,
  caret: number,
  steps: number,
  strengthOf: (name: string) => number,
): Edit | undefined {
  const lora = parseLoras(text).find(
    (one) => one.start <= caret && caret <= one.end,
  );
  if (lora === undefined) {
    return undefined;
  }
  const from = lora.strength ?? strengthOf(lora.name);
  const moved = Math.round((from + steps * STEP) * 10) / 10;
  const strength = Math.min(Math.max(moved, -STRENGTH_MOST), STRENGTH_MOST);
  const head = `<lora:${lora.name}`;
  const insert = `${head}:${written(strength)}>`;
  return {
    from: lora.start,
    to: lora.end,
    insert,
    caret:
      caret - lora.start <= head.length ? caret : lora.start + insert.length,
  };
}

/** Removes one parsed LoRA span from `text`, taking matching following trigger words when the
 * LoRA stands as a comma/newline-separated item, or collapsing inline spaces when comma-less. */
function removeSingleLora(
  text: string,
  target: ParsedLora,
  words: readonly string[],
): Edit {
  const escaped = escapes(text);
  let before = target.start;
  while (
    before > 0 &&
    (text[before - 1] === " " || text[before - 1] === "\t")
  ) {
    before -= 1;
  }
  let after = target.end;
  while (after < text.length && (text[after] === " " || text[after] === "\t")) {
    after += 1;
  }
  const atItemStart = before === 0 || separates(text, escaped, before - 1);
  const atItemEnd = after === text.length || separates(text, escaped, after);
  if (atItemStart && atItemEnd) {
    const all = items(text);
    const at = all.findIndex(
      (one) => one.start === target.start && one.end === target.end,
    );
    const followed =
      at >= 0 &&
      words.length > 0 &&
      words.every((word, index) => all[at + 1 + index]?.text === word);
    const lastEnd = followed ? all[at + words.length].end : target.end;
    return cut(text, target.start, lastEnd);
  }
  let from = target.start;
  let to = target.end;
  const hasBeforeSpace = before < target.start;
  const hasAfterSpace = after > target.end;
  if (hasBeforeSpace && hasAfterSpace) {
    // Collapse surrounding spaces to a single space.
    to = after;
  } else if (atItemStart && hasAfterSpace) {
    to = after;
  } else if (atItemEnd && hasBeforeSpace) {
    from = before;
  }
  return { from, to, insert: "", caret: from };
}

/** The edit that takes every occurrence of LoRA `name` out of `text`, with the trained `words`
 * it was put in with while they follow it as they were written; null where no item names it. */
export function removedLora(
  text: string,
  name: string,
  words: readonly string[],
): Edit | null {
  const needle = name.toLowerCase();
  const matches = parseLoras(text).filter(
    (one) => one.name.toLowerCase() === needle,
  );
  if (matches.length === 0) {
    return null;
  }
  if (matches.length === 1) {
    return removeSingleLora(text, matches[0], words);
  }
  let next = text;
  let caret = 0;
  for (let i = matches.length - 1; i >= 0; i -= 1) {
    const current = parseLoras(next).filter(
      (one) => one.name.toLowerCase() === needle,
    );
    const target = current[i] ?? current[current.length - 1];
    if (target === undefined) {
      break;
    }
    const edit = removeSingleLora(next, target, words);
    next = next.slice(0, edit.from) + edit.insert + next.slice(edit.to);
    caret = edit.caret;
  }
  return {
    from: 0,
    to: text.length,
    insert: next,
    caret: Math.min(caret, next.length),
  };
}

/** The edit that takes what lies from `start` to `end` of `text` out, with the comma after it,
 * else the one before it. */
function cut(text: string, start: number, end: number): Edit {
  let from = start;
  let to = end;
  let after = to;
  while (after < text.length && text[after] === " ") {
    after += 1;
  }
  if (text[after] === ",") {
    to = after + 1;
    while (to < text.length && text[to] === " ") {
      to += 1;
    }
  } else {
    let before = from;
    while (before > 0 && text[before - 1] === " ") {
      before -= 1;
    }
    if (before > 0 && text[before - 1] === ",") {
      from = before - 1;
    }
  }
  // a line it was alone on goes with it, and no empty line is left
  const lineStart = text.lastIndexOf("\n", from - 1) + 1;
  const next = text.indexOf("\n", to);
  const lineEnd = next < 0 ? text.length : next;
  if (
    text.slice(lineStart, from).trim() === "" &&
    text.slice(to, lineEnd).trim() === ""
  ) {
    if (lineEnd < text.length) {
      from = lineStart;
      to = lineEnd + 1;
    } else if (lineStart > 0) {
      from = lineStart - 1;
      to = lineEnd;
    }
  }
  return { from, to, insert: "", caret: from };
}

/** A LoRA reference found in a prompt, with its character span. */
export interface ParsedLora {
  name: string;
  strength: number | null;
  start: number;
  end: number;
}

/** Parses every `<lora:name[:strength]>` in `text` using the same rules as backend `prompt::parse`,
 * preserving order and character spans. */
export function parseLoras(text: string): ParsedLora[] {
  const found: ParsedLora[] = [];
  for (const raw of parseRaw(text)) {
    if (raw.lora !== null) {
      found.push(raw.lora);
    }
  }
  return found;
}

function formatStrength(strength: number): string {
  const clamped = Math.min(Math.max(strength, -STRENGTH_MOST), STRENGTH_MOST);
  const rounded = Math.round(clamped * 10) / 10;
  return (Object.is(rounded, -0) ? 0 : rounded).toFixed(1);
}

/** Replaces the strength of `<lora:name:...>` in `text`, clamped to `-5.0..=5.0` with 1 decimal. */
export function setLoraStrength(
  text: string,
  name: string,
  strength: number,
): string {
  const needle = name.toLowerCase();
  const formatted = formatStrength(strength);
  const matches = parseLoras(text).filter(
    (lora) => lora.name.toLowerCase() === needle,
  );
  if (matches.length === 0) {
    return text;
  }
  let next = text;
  for (let i = matches.length - 1; i >= 0; i -= 1) {
    const lora = matches[i];
    next =
      next.slice(0, lora.start) +
      `<lora:${lora.name}:${formatted}>` +
      next.slice(lora.end);
  }
  return next;
}

function appendCommaSeparated(text: string, parts: readonly string[]): string {
  if (parts.length === 0) {
    return text;
  }
  const addition = parts.join(", ");
  if (text.trim() === "") {
    return addition;
  }
  let end = text.length;
  while (end > 0 && /\s/.test(text[end - 1])) {
    end -= 1;
  }
  const hasComma = end > 0 && text[end - 1] === ",";
  return text.slice(0, end) + (hasComma ? ` ${addition}` : `, ${addition}`);
}

/** Appends any `triggers` not already present in `text`, without duplicate commas or duplicates. */
export function insertTriggers(
  text: string,
  triggers: readonly string[],
): string {
  const present = names(text);
  const toAdd: string[] = [];
  for (const raw of triggers) {
    const trimmed = raw.trim();
    if (trimmed === "") {
      continue;
    }
    const key = tagOf(trimmed);
    if (!present.has(key)) {
      present.add(key);
      toAdd.push(trimmed);
    }
  }
  return appendCommaSeparated(text, toAdd);
}

/** Inserts `<lora:name:strength>` and any missing `triggers` if `name` is not already in `text`. */
export function upsertLora(
  text: string,
  name: string,
  strength: number,
  triggers: readonly string[],
): string {
  const needle = name.toLowerCase();
  if (parseLoras(text).some((lora) => lora.name.toLowerCase() === needle)) {
    return text;
  }
  const tag = `<lora:${name}:${formatStrength(strength)}>`;
  const withLora = appendCommaSeparated(text, [tag]);
  return insertTriggers(withLora, triggers);
}

/** `text` as a set keeps it: without the separators and spaces at its ends, but an escaped
 * comma. */
export function kept(text: string): string {
  const escaped = escapes(text);
  const loose = (at: number) =>
    /\s/.test(text[at]) || (text[at] === "," && !escaped[at]);
  let start = 0;
  let end = text.length;
  while (start < end && loose(start)) {
    start += 1;
  }
  while (end > start && loose(end - 1)) {
    end -= 1;
  }
  return text.slice(start, end);
}
