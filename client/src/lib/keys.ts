// The keys of the page, in one place: what each does where, and the list the help shows.
import type { Screen } from "./router.svelte";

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
  | "leave"
  | "tags"
  | "history"
  | "save"
  | "relay"
  | "select"
  | "unselect"
  | "gachas"
  | "edits"
  | "album"
  | "label";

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
  t: "tags",
  a: "relay",
  x: "select",
  Escape: "unselect",
  g: "gachas",
  e: "edits",
  s: "album",
  L: "label",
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
  a: "relay",
  s: "album",
  L: "label",
};

/** What a held key does not repeat. */
const ONCE: ReadonlySet<Action> = new Set([
  "final",
  "help",
  "submit",
  "select",
  "album",
  "label",
]);

/** What `event` does `where` it is pressed, if anything. Keys with Alt, and with Ctrl or
 * Command but for drawing from a field, and what an IME composes are left to the browser. */
export function action(event: KeyLike, where: Where): Action | null {
  if (event.isComposing || event.altKey) {
    return null;
  }
  // a letter with Ctrl alone, also as a Caps Lock names it (in capitals)
  const letter =
    event.ctrlKey && !event.metaKey && !event.shiftKey
      ? event.key.toLowerCase()
      : null;
  // the history opens wherever the keys are, in place of the browser's reload
  if (letter === "r") {
    return event.repeat ? null : "history";
  }
  // what is chosen in a prompt is kept as a set, in place of the browser's save, wherever
  // the keys are
  if (letter === "s") {
    return event.repeat ? null : "save";
  }
  // the words by their categories open and close from a field too
  if (
    where !== "viewer" &&
    event.key === "/" &&
    event.ctrlKey &&
    !event.metaKey &&
    !event.shiftKey
  ) {
    return event.repeat ? null : "tags";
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

/** Whether `event` is a key the page keeps from the browser wherever the keys are, though it
 * does nothing there: Ctrl+K, the browser's search bar, also under a Caps Lock. With another
 * modifier, and while an IME composes, the key is left alone. */
export function suppresses(event: KeyLike): boolean {
  return (
    !event.isComposing &&
    event.ctrlKey &&
    !event.metaKey &&
    !event.altKey &&
    !event.shiftKey &&
    event.key.toLowerCase() === "k"
  );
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

/** What a key does in a prompt field: in the list of the candidates, or to the weight. "pass"
 * closes the list and leaves the key to the field and the page. */
export type Completing =
  "next" | "previous" | "choose" | "close" | "pass" | "heavier" | "lighter";

/** Where the list of a prompt field stands: closed, open with nothing chosen, or one chosen. */
export type ListState = "closed" | "open" | "chosen";

/** What `event` does in a prompt field whose list is `state`, on macOS when `mac`. An IME that
 * composes keeps every key. Nothing is chosen when the list opens: Tab takes the first, Enter
 * only one chosen, and a bare ↑ is the field's then. */
export function completing(
  event: KeyLike,
  state: ListState,
  mac: boolean,
): Completing | null {
  if (event.isComposing) {
    return null;
  }
  const { key, ctrlKey, metaKey, altKey, shiftKey } = event;
  if (state !== "closed") {
    if ((ctrlKey || metaKey) && key === "Enter") {
      return "pass";
    }
    if (metaKey || altKey) {
      return null;
    }
    const chosen = state === "chosen";
    // a letter with Ctrl alone, also as a Caps Lock names it (in capitals)
    const letter = ctrlKey && !shiftKey ? key.toLowerCase() : null;
    if (key === "ArrowDown" || letter === "j") {
      return "next";
    }
    if (key === "ArrowUp" && !ctrlKey && !chosen) {
      return "pass";
    }
    if (key === "ArrowUp" || letter === "k") {
      return "previous";
    }
    if (!ctrlKey && !shiftKey && key === "Tab") {
      return "choose";
    }
    if (!ctrlKey && !shiftKey && key === "Enter") {
      return chosen ? "choose" : "pass";
    }
    if (key === "Escape") {
      return "close";
    }
    if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(key)) {
      return "pass";
    }
    return null;
  }
  if (key !== "ArrowUp" && key !== "ArrowDown") {
    return null;
  }
  // macOS has Control and the arrows for its own; Option and Command move nothing there
  const weighs = mac
    ? altKey && metaKey && !ctrlKey && !shiftKey
    : ctrlKey && !altKey && !metaKey && !shiftKey;
  if (!weighs) {
    return null;
  }
  return key === "ArrowUp" ? "heavier" : "lighter";
}

/** What a key does to a picture of a list the keys are on (the pictures of a character, of an
 * edit): moves it one before or after, or takes it off. */
export type Arranging = "earlier" | "later" | "remove";

const EARLIER = new Set(["ArrowUp", "ArrowLeft", "K", "H"]);
const LATER = new Set(["ArrowDown", "ArrowRight", "J", "L"]);

/** What `event` does to the picture the keys are on: Shift with an arrow (or h j k l) moves it,
 * Delete and Backspace take it off. What an IME composes, and keys with Ctrl, Alt or Command,
 * are left alone. */
export function arranging(event: KeyLike): Arranging | null {
  const { key, ctrlKey, metaKey, altKey, shiftKey, isComposing } = event;
  if (isComposing || ctrlKey || metaKey || altKey) {
    return null;
  }
  if (shiftKey && EARLIER.has(key)) {
    return "earlier";
  }
  if (shiftKey && LATER.has(key)) {
    return "later";
  }
  if (!shiftKey && (key === "Delete" || key === "Backspace")) {
    return event.repeat ? null : "remove";
  }
  return null;
}

/** The kinds of input that are typing: what opens the list of the candidates. */
const TYPING = new Set([
  "insertText",
  "insertCompositionText",
  "deleteContentBackward",
  "deleteContentForward",
  "deleteWordBackward",
  "deleteWordForward",
]);

/** Whether an input of `kind` (an `InputEvent`'s `inputType`) is typing: pasting, undoing and a
 * line break are not. */
export function typing(kind: string): boolean {
  return TYPING.has(kind);
}

/** What a key does in the history: move among its entries, bring one back (with what it was
 * drawn with), or let it go. */
export type Recalling = "next" | "previous" | "restore" | "whole" | "remove";

/** What `event` does in the search of the history, on macOS when `mac`. An IME that composes
 * keeps every key. */
export function recalling(event: KeyLike, mac: boolean): Recalling | null {
  if (event.isComposing) {
    return null;
  }
  const { key, ctrlKey, metaKey, altKey, shiftKey } = event;
  // the Control of macOS deletes forward in a field: Command lets an entry go there
  if (
    key.toLowerCase() === "d" &&
    !altKey &&
    !shiftKey &&
    (mac ? metaKey && !ctrlKey : ctrlKey && !metaKey)
  ) {
    return "remove";
  }
  if (metaKey || altKey) {
    return null;
  }
  // a letter with Ctrl alone, also as a Caps Lock names it (in capitals)
  const letter = ctrlKey && !shiftKey ? key.toLowerCase() : null;
  if (key === "ArrowDown" || letter === "j") {
    return "next";
  }
  if (key === "ArrowUp" || letter === "k") {
    return "previous";
  }
  if (key === "Enter" && !ctrlKey) {
    return shiftKey ? "whole" : "restore";
  }
  return null;
}

/** A line of the help: the keys, and what they do, on the screen they act on. */
export interface Shortcut {
  keys: string[];
  description: string;
  group:
    | "一覧"
    | "拡大中"
    | "入力"
    | "補完の候補"
    | "重み"
    | "語を選ぶ"
    | "描き直し"
    | "履歴"
    | "語を探す"
    | "選ぶ"
    | "アルバム"
    | "並べ替え"
    | "全般";
}

/** All major shortcut groups in display order, shown when opened from Settings. */
export const ALL_GROUPS: readonly Shortcut["group"][] = [
  "一覧",
  "拡大中",
  "入力",
  "補完の候補",
  "重み",
  "語を選ぶ",
  "描き直し",
  "選ぶ",
  "アルバム",
  "並べ替え",
  "語を探す",
  "履歴",
  "全般",
];

/** The groups of the keys each screen has, in the order the help lists them. */
export const GROUPS: Record<Screen, Shortcut["group"][]> = {
  gacha: [
    "一覧",
    "拡大中",
    "入力",
    "補完の候補",
    "重み",
    "語を選ぶ",
    "描き直し",
    "アルバム",
    "履歴",
    "全般",
  ],
  edit: [
    "一覧",
    "拡大中",
    "入力",
    "並べ替え",
    "補完の候補",
    "重み",
    "語を選ぶ",
    "描き直し",
    "アルバム",
    "履歴",
    "全般",
  ],
  shelf: ["一覧", "選ぶ", "アルバム", "拡大中", "描き直し", "履歴", "全般"],
  album: ["一覧", "選ぶ", "アルバム", "拡大中", "履歴", "全般"],
  inbox: ["履歴", "全般"],
  characters: ["並べ替え", "補完の候補", "重み", "履歴", "全般"],
  templates: ["並べ替え", "補完の候補", "重み", "履歴", "全般"],
  settings: ["語を探す", "履歴", "全般"],
  sets: ["履歴", "全般"],
  loras: ["履歴", "全般"],
  poses: ["補完の候補", "重み", "履歴", "全般"],
  models3d: ["履歴", "全般"],
};

/** The lines of the help, with the keys of macOS when `mac`, for the desk `desk` (the edits
 * name their prompt the instruction, and their asking an edit). */
export function shortcuts(
  mac: boolean,
  desk: "gacha" | "edit" = "gacha",
): Shortcut[] {
  const control = mac ? "Control" : "Ctrl";
  const edits = desk === "edit";
  return [
    ...SHORTCUTS,
    {
      keys: ["i"],
      description: edits ? "指示へ" : "プロンプトへ",
      group: "入力",
    },
    {
      keys: ["Ctrl+Enter"],
      description: `${edits ? "加工する" : "回す"}（一覧が出ていても）`,
      group: "入力",
    },
    {
      keys: ["↓", `${control}+↓`, `${control}+J`],
      description: "候補へ入る・次の候補へ",
      group: "補完の候補",
    },
    {
      keys: ["↑", `${control}+↑`, `${control}+K`],
      description:
        "前の候補へ（先頭からは何も選ばない状態へ。何も選んでいない時の↑は欄のカーソル移動）",
      group: "補完の候補",
    },
    {
      keys: ["Tab"],
      description: "選んだ候補で置き換える（選んでいなければ先頭の候補）",
      group: "補完の候補",
    },
    {
      keys: ["Enter"],
      description: "選んだ候補で置き換える（選んでいなければ改行）",
      group: "補完の候補",
    },
    { keys: ["Esc"], description: "一覧を閉じる", group: "補完の候補" },
    {
      keys: [`${control}+S`],
      description:
        "選んだ範囲（無ければ欄の全体）をセットとして保存（欄の外からは最後に使った欄）",
      group: "入力",
    },
    { keys: ["[", "]"], description: "筆を細く・太く", group: "描き直し" },
    {
      keys: ["e"],
      description: "筆と消しゴムを切り替える",
      group: "描き直し",
    },
    { keys: ["v"], description: "塗った所を隠す・見せる", group: "描き直し" },
    {
      keys: [
        mac ? "⌘Z" : "Ctrl+Z",
        mac ? "⇧⌘Z" : "Ctrl+Shift+Z",
        ...(mac ? [] : ["Ctrl+Y"]),
      ],
      description: "1手ずつ取り消す・やり直す",
      group: "描き直し",
    },
    {
      keys: [mac ? "⌘Enter" : "Ctrl+Enter"],
      description: "描き直しを頼む",
      group: "描き直し",
    },
    {
      keys: [`${control}+R`],
      description: "プロンプト履歴を開く（どこからでも）",
      group: "履歴",
    },
    {
      keys: ["↑", "↓", `${control}+J`, `${control}+K`],
      description: "履歴を移る",
      group: "履歴",
    },
    {
      keys: ["Enter"],
      description: "プロンプトとネガティブを欄へ戻す",
      group: "履歴",
    },
    {
      keys: ["Shift+Enter"],
      description: "モデルと寸法・枚数も一緒に戻す",
      group: "履歴",
    },
    {
      keys: [mac ? "⌘D" : "Ctrl+D"],
      description: "履歴から消す（確かめてから）",
      group: "履歴",
    },
    { keys: ["Esc"], description: "閉じる", group: "履歴" },
    {
      keys: [`${control}+/`, "t"],
      description:
        "分類から語を選ぶ面を開く。開いていれば面の外からは面へ、面の中からは閉じる（tは一覧から開く）",
      group: "語を選ぶ",
    },
    {
      keys: ["j", "k", "↑", "↓"],
      description: "区分・語を移る",
      group: "語を選ぶ",
    },
    {
      keys: ["l", "→", "h", "←"],
      description: "語へ入る・区分へ戻る",
      group: "語を選ぶ",
    },
    {
      keys: ["Enter", "Space"],
      description: "語を入れる・入っている語を外す",
      group: "語を選ぶ",
    },
    { keys: ["e"], description: "語の上書きを開く", group: "語を選ぶ" },
    {
      keys: [mac ? "⌥S" : "Alt+S"],
      description: "絞り込みの範囲（この区分・辞典全体）を切り替える",
      group: "語を選ぶ",
    },
    { keys: ["/"], description: "絞り込みへ", group: "語を選ぶ" },
    { keys: ["Esc"], description: "面を閉じる", group: "語を選ぶ" },
    {
      keys: mac ? ["⌥⌘↑", "⌥⌘↓"] : ["Ctrl+↑", "Ctrl+↓"],
      description:
        "カーソルの項目の重みを0.1上げる・下げる（一覧が出ていない時）",
      group: "重み",
    },
  ];
}

const SHORTCUTS: readonly Shortcut[] = [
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
  {
    keys: ["Shift+F10", "メニューキー"],
    description:
      "升の絵の操作のメニューを開く（右クリックと同じ。Shift+右クリックはブラウザのメニュー）",
    group: "一覧",
  },
  {
    keys: ["h", "k", "←", "↑"],
    description: "前の絵・候補へ（全画面表示中も）",
    group: "拡大中",
  },
  {
    keys: ["l", "j", "→", "↓"],
    description: "次の絵・候補へ（全画面表示中も）",
    group: "拡大中",
  },
  {
    keys: ["a"],
    description: "棚の絵を加工へ渡す（ほかの使い方は「使う」のボタンから）",
    group: "拡大中",
  },
  {
    keys: ["f"],
    description: "本番出力を頼む・できた本番を開く",
    group: "拡大中",
  },
  {
    keys: ["Esc"],
    description: "全画面表示を閉じる・拡大を閉じる",
    group: "拡大中",
  },
  { keys: ["g"], description: "ガチャへ", group: "全般" },
  { keys: ["e"], description: "加工へ", group: "全般" },
  {
    keys: ["a"],
    description: "棚の絵を加工の入力へ渡す（加工の画面へ移る）",
    group: "一覧",
  },
  {
    keys: ["Shift+↑", "Shift+↓", "Shift+←", "Shift+→"],
    description:
      "絵や段を1つ前・後へ（加工の入力の絵、キャラクターの束の絵、流れの段で）",
    group: "並べ替え",
  },
  {
    keys: ["Shift+K", "Shift+J", "Shift+H", "Shift+L"],
    description: "同じく1つ前・後へ（その絵や段で）",
    group: "並べ替え",
  },
  {
    keys: ["Delete", "Backspace"],
    description: "外す（その絵や段で）",
    group: "並べ替え",
  },
  {
    keys: ["Enter"],
    description: "指示に札を入れる（加工の入力の絵で）",
    group: "並べ替え",
  },
  {
    keys: ["s"],
    description: "アルバムに入れる・外す（升でも拡大中でも）",
    group: "アルバム",
  },
  {
    keys: ["Shift+L"],
    description: "ラベルを貼る・はがす（選んでいる間は選んだ絵に）",
    group: "アルバム",
  },
  { keys: ["x"], description: "升を選ぶ・選んだ升を外す", group: "選ぶ" },
  {
    keys: ["Enter", "Space"],
    description: "選んでいる間は升を選ぶ・外す",
    group: "選ぶ",
  },
  { keys: ["Esc"], description: "選ぶのをやめる", group: "選ぶ" },
  { keys: ["↑", "↓"], description: "候補を移る", group: "語を探す" },
  { keys: ["Enter"], description: "選んで直す", group: "語を探す" },
  { keys: ["Esc"], description: "候補を閉じる", group: "語を探す" },
  { keys: ["Esc"], description: "閉じる・入力欄から出る", group: "全般" },
  { keys: ["?"], description: "この一覧", group: "全般" },
];
