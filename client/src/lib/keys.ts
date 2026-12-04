// The keys of the page, in one place: what each does where, and the list the help shows.

/** What a key does. */
export type Action =
  | "left"
  | "right"
  | "up"
  | "down"
  | "final"
  | "prompt"
  | "help"
  | "previous"
  | "next"
  | "submit"
  | "leave";

/** Where a key is pressed: among the cells, in the viewer of a candidate, or in a field. */
export type Where = "list" | "viewer" | "field";

/** What of a keyboard event the keys read. */
export interface KeyLike {
  key: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  repeat: boolean;
  isComposing: boolean;
}

const LIST: Record<string, Action> = {
  ArrowLeft: "left",
  h: "left",
  ArrowRight: "right",
  l: "right",
  ArrowUp: "up",
  k: "up",
  ArrowDown: "down",
  j: "down",
  f: "final",
  i: "prompt",
  "?": "help",
};

const VIEWER: Record<string, Action> = {
  ArrowLeft: "previous",
  h: "previous",
  ArrowUp: "previous",
  k: "previous",
  ArrowRight: "next",
  l: "next",
  ArrowDown: "next",
  j: "next",
  f: "final",
};

/** What a held key does not repeat. */
const ONCE: ReadonlySet<Action> = new Set(["final", "help", "submit"]);

/** What `event` does `where` it is pressed, if anything. Keys with Alt, and with Ctrl or
 * Command but for drawing from a field, and what an IME composes are left to the browser. */
export function action(event: KeyLike, where: Where): Action | null {
  if (event.isComposing || event.altKey) {
    return null;
  }
  let found: Action | null = null;
  if (where === "field") {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      found = "submit";
    } else if (event.key === "Escape" && !event.ctrlKey && !event.metaKey) {
      found = "leave";
    }
  } else if (!event.ctrlKey && !event.metaKey) {
    // a named key with Shift is the browser's (selection); a letter holds Shift in itself
    if (event.shiftKey && event.key.length > 1) {
      return null;
    }
    found = (where === "list" ? LIST : VIEWER)[event.key] ?? null;
  }
  if (found !== null && event.repeat && ONCE.has(found)) {
    return null;
  }
  return found;
}

const TEXT_INPUTS = new Set([
  "text",
  "number",
  "search",
  "email",
  "url",
  "tel",
  "password",
]);

/** Whether `element` takes the keys typed into it, so that the page leaves them to it. */
export function editable(element: Element | null): boolean {
  if (element === null) {
    return false;
  }
  const tag = element.tagName;
  if (tag === "TEXTAREA" || tag === "SELECT") {
    return true;
  }
  if (tag === "INPUT") {
    return TEXT_INPUTS.has(
      (element.getAttribute("type") ?? "text").toLowerCase(),
    );
  }
  return (
    element instanceof HTMLElement &&
    (element.isContentEditable ||
      element.closest('[contenteditable="true"], [contenteditable=""]') !==
        null)
  );
}

/** A line of the help: the keys, and what they do, on the screen they act on. */
export interface Shortcut {
  keys: string[];
  description: string;
  group: "一覧" | "拡大中" | "入力" | "語を探す" | "全般";
}

/** The groups of the keys each screen has, in the order the help lists them. */
export const GROUPS: Record<"gacha" | "settings", Shortcut["group"][]> = {
  gacha: ["一覧", "拡大中", "入力", "全般"],
  settings: ["語を探す", "全般"],
};

export const SHORTCUTS: readonly Shortcut[] = [
  { keys: ["h", "←"], description: "左へ", group: "一覧" },
  { keys: ["l", "→"], description: "右へ", group: "一覧" },
  { keys: ["k", "↑"], description: "上へ", group: "一覧" },
  { keys: ["j", "↓"], description: "下へ", group: "一覧" },
  { keys: ["Enter", "Space"], description: "拡大する", group: "一覧" },
  {
    keys: ["f"],
    description: "本番出力を頼む・できた本番を開く",
    group: "一覧",
  },
  { keys: ["h", "k", "←", "↑"], description: "前の候補へ", group: "拡大中" },
  { keys: ["l", "j", "→", "↓"], description: "次の候補へ", group: "拡大中" },
  {
    keys: ["f"],
    description: "本番出力を頼む・できた本番を開く",
    group: "拡大中",
  },
  { keys: ["i"], description: "プロンプトへ", group: "入力" },
  { keys: ["Ctrl+Enter"], description: "回す", group: "入力" },
  { keys: ["↑", "↓"], description: "候補を移る", group: "語を探す" },
  { keys: ["Enter"], description: "選んで直す", group: "語を探す" },
  { keys: ["Esc"], description: "候補を閉じる", group: "語を探す" },
  { keys: ["Esc"], description: "閉じる・入力欄から出る", group: "全般" },
  { keys: ["?"], description: "この一覧", group: "全般" },
];
