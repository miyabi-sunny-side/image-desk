// The screens of the page, each at a path of its own: a reload stays on it, and the browser's
// Back goes to the one before.

export type Screen =
  | "gacha"
  | "edit"
  | "shelf"
  | "album"
  | "characters"
  | "templates"
  | "inbox"
  | "settings"
  | "sets"
  | "loras"
  | "poses";

export const PATHS: Record<Screen, string> = {
  gacha: "/",
  edit: "/edit",
  shelf: "/shelf",
  album: "/album",
  characters: "/characters",
  templates: "/templates",
  inbox: "/inbox",
  settings: "/settings",
  sets: "/sets",
  loras: "/loras",
  poses: "/poses",
};

/** The name of each screen, as the browser's title tells it. */
export const TITLES: Record<Screen, string> = {
  gacha: "ガチャ",
  edit: "加工",
  shelf: "棚",
  album: "アルバム",
  characters: "キャラクター",
  templates: "型と流れ",
  inbox: "受信箱",
  settings: "設定",
  sets: "プロンプトセット",
  loras: "LoRA",
  poses: "ポーズ",
};

/** The screen at `path`: the gachas for any path no other screen has. */
export function screenOf(path: string): Screen {
  const trimmed = path.length > 1 ? path.replace(/\/+$/, "") : path;
  const found = (Object.entries(PATHS) as [Screen, string][]).find(
    ([, at]) => at === trimmed,
  );
  return found?.[0] ?? "gacha";
}

const current = $state<{ screen: Screen }>({
  screen: screenOf(window.location.pathname),
});

/** The screen shown. */
export const router = {
  get screen(): Screen {
    return current.screen;
  },
};

/** Shows `screen`, as a new step of the browser's history. */
export function go(screen: Screen): void {
  if (screen === current.screen) {
    return;
  }
  window.history.pushState({}, "", PATHS[screen]);
  current.screen = screen;
  window.scrollTo?.(0, 0);
}

/** Follows the browser's Back and Forward. */
export function follow(): () => void {
  const moved = () => {
    current.screen = screenOf(window.location.pathname);
  };
  window.addEventListener("popstate", moved);
  return () => window.removeEventListener("popstate", moved);
}

/** Whether `screen` is a desk of the form and the pictures: the gachas or the edits. */
export function onDesk(screen: Screen = current.screen): boolean {
  return screen === "gacha" || screen === "edit";
}
