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

/** The items of `text` between its separators (unescaped commas and line breaks), trimmed; the
 * blank ones are left out. */
export function items(text: string): Item[] {
  const escaped = escapes(text);
  const found: Item[] = [];
  let from = 0;
  for (let at = 0; at <= text.length; at += 1) {
    if (at < text.length && !separates(text, escaped, at)) {
      continue;
    }
    let start = from;
    let end = at;
    while (start < end && /\s/.test(text[start])) {
      start += 1;
    }
    while (end > start && /\s/.test(text[end - 1])) {
      end -= 1;
    }
    if (end > start) {
      found.push({ start, end, text: text.slice(start, end) });
    }
    from = at + 1;
  }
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
  return inner.replace(/\\(.)/g, "$1").toLowerCase().replace(/\s+/g, "_");
}

/** The tags the items of `text` name. */
export function names(text: string): Set<string> {
  return new Set(items(text).map((item) => tagOf(item.text)));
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

/** How a LoRA is written as an item: `<lora:name>` or `<lora:name:strength>`. */
const LORA = /^<lora:([^:>]+)(?::([^>]*))?>$/i;

/** The LoRA an item written as `text` names, and the strength written, if one is. */
export function loraOf(
  text: string,
): { name: string; strength: number | null } | null {
  const found = LORA.exec(text.trim());
  if (found === null) {
    return null;
  }
  const written = found[2]?.trim() ?? "";
  const strength = written === "" ? Number.NaN : Number(written);
  return {
    name: found[1],
    strength: Number.isFinite(strength) ? strength : null,
  };
}

/** The names of the LoRAs the items of `text` name. */
export function lorasIn(text: string): Set<string> {
  const found = new Set<string>();
  for (const item of items(text)) {
    const lora = loraOf(item.text);
    if (lora !== null) {
      found.add(lora.name);
    }
  }
  return found;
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
  const item = items(text).find(
    (one) => one.start <= caret && caret <= one.end,
  );
  const lora = item === undefined ? null : loraOf(item.text);
  if (item === undefined || lora === null) {
    return undefined;
  }
  const from = lora.strength ?? strengthOf(lora.name);
  const moved = Math.round((from + steps * STEP) * 10) / 10;
  const strength = Math.min(Math.max(moved, -STRENGTH_MOST), STRENGTH_MOST);
  const head = `<lora:${lora.name}`;
  const insert = `${head}:${written(strength)}>`;
  return {
    from: item.start,
    to: item.end,
    insert,
    caret:
      caret - item.start <= head.length ? caret : item.start + insert.length,
  };
}

/** The edit that takes the LoRA `name` out of `text`, with the trained `words` it was put in
 * with while they follow it as they were written; null where no item names it. */
export function removedLora(
  text: string,
  name: string,
  words: readonly string[],
): Edit | null {
  const all = items(text);
  const needle = name.toLowerCase();
  const at = all.findIndex(
    (one) => loraOf(one.text)?.name.toLowerCase() === needle,
  );
  if (at < 0) {
    return null;
  }
  const followed =
    words.length > 0 &&
    words.every((word, index) => all[at + 1 + index]?.text === word);
  const last = all[followed ? at + words.length : at];
  return cut(text, all[at].start, last.end);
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

/** Parses every `<lora:name[:strength]>` item in `text`, preserving order and spans. */
export function parseLoras(text: string): ParsedLora[] {
  const found: ParsedLora[] = [];
  for (const item of items(text)) {
    const lora = loraOf(item.text);
    if (lora !== null) {
      found.push({
        name: lora.name,
        strength: lora.strength,
        start: item.start,
        end: item.end,
      });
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
