// Pure helpers for prompt presets and character text selection.
import type { SetCategory } from "./api";
import { items, names, removed, tagOf, type Edit } from "./prompting";

export type PresetTab = "all" | SetCategory;

export const SET_CATEGORIES: readonly { value: SetCategory; label: string }[] =
  [
    { value: "character", label: "キャラ" },
    { value: "composition", label: "構図" },
    { value: "pose", label: "ポーズ・動き" },
    { value: "style", label: "画風・品質" },
    { value: "other", label: "その他" },
  ];

export const PICKER_TABS: readonly { value: PresetTab; label: string }[] = [
  { value: "all", label: "すべて" },
  ...SET_CATEGORIES,
];

export function categoryLabel(category: SetCategory): string {
  return (
    SET_CATEGORIES.find((one) => one.value === category)?.label ?? "その他"
  );
}

/** Families prompted in natural language words rather than Danbooru tags, matching backend
 * `prompt::syntax`. */
const WORDS_FAMILIES = new Set([
  "krea2",
  "minimax-h3-image",
  "p-h3-image",
  "qwen-image-2.1",
]);

/** Text to insert for a character given the selected model family, matching `characters::insert`. */
export function characterPrompt(
  character: { tags: string; description: string },
  family: string | null,
): string {
  const tags = character.tags.trim();
  const description = character.description.trim();
  const words = family !== null && WORDS_FAMILIES.has(family);
  const [first, other] = words ? [description, tags] : [tags, description];
  return first !== "" ? first : other;
}

/** Whether every item in `body` is already present in `text`. */
export function hasPreset(text: string, body: string): boolean {
  const wanted = items(body);
  if (wanted.length === 0) {
    return false;
  }
  const present = names(text);
  return wanted.every((item) => present.has(tagOf(item.text)));
}

/** Appends items from `body` not already present in `text`, without duplicate commas. */
export function appendPreset(text: string, body: string): Edit | null {
  const present = names(text);
  const missing = items(body)
    .filter((item) => !present.has(tagOf(item.text)))
    .map((item) => item.text);
  if (missing.length === 0) {
    return null;
  }
  const addition = missing.join(", ");
  if (text.trim() === "") {
    return {
      from: 0,
      to: text.length,
      insert: addition,
      caret: addition.length,
    };
  }
  let end = text.length;
  while (end > 0 && /\s/.test(text[end - 1])) {
    end -= 1;
  }
  const hasComma = end > 0 && text[end - 1] === ",";
  const insert = hasComma ? ` ${addition}` : `, ${addition}`;
  return {
    from: end,
    to: text.length,
    insert,
    caret: end + insert.length,
  };
}

/** Removes all items of `body` from `text` in a single atomic edit. */
export function removePreset(text: string, body: string): Edit | null {
  const wanted = items(body);
  if (wanted.length === 0) {
    return null;
  }
  let next = text;
  let changed = false;
  for (const item of wanted) {
    const edit = removed(next, tagOf(item.text));
    if (edit !== null) {
      next = next.slice(0, edit.from) + edit.insert + next.slice(edit.to);
      changed = true;
    }
  }
  if (!changed) {
    return null;
  }
  const trimmed = next.trim();
  return { from: 0, to: text.length, insert: trimmed, caret: trimmed.length };
}

/** Toggles `body` in `text`: removes it if all items are present, otherwise appends missing items. */
export function togglePreset(text: string, body: string): Edit | null {
  return hasPreset(text, body)
    ? removePreset(text, body)
    : appendPreset(text, body);
}

/** Case-insensitive whitespace-tokenized substring match across fields. */
export function matchesQuery(
  query: string,
  fields: readonly (string | null | undefined)[],
): boolean {
  const tokens = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter((token) => token !== "");
  if (tokens.length === 0) {
    return true;
  }
  const haystack = fields
    .filter((field): field is string => field != null && field !== "")
    .join(" ")
    .toLowerCase();
  return tokens.every((token) => haystack.includes(token));
}
