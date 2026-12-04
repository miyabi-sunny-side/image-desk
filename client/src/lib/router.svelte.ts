// The screens of the page, each at a path of its own: a reload stays on it, and the browser's
// Back goes to the one before.

export type Screen = "gacha" | "settings" | "sets" | "loras";

export const PATHS: Record<Screen, string> = {
  gacha: "/",
  settings: "/settings",
  sets: "/sets",
  loras: "/loras",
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
