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
  | "poses"
  | "models3d";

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
  models3d: "/models-3d",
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
  models3d: "3Dモデル",
};

/** The screen at `path`: the gachas for any path no other screen has. */
export function screenOf(path: string): Screen {
  const trimmed = path.length > 1 ? path.replace(/\/+$/, "") : path;
  const found = (Object.entries(PATHS) as [Screen, string][]).find(
    ([, at]) => at === trimmed,
  );
  return found?.[0] ?? "gacha";
}

/** Parses a positive integer `character_id` from a URL query string. */
export function characterFilterOf(search: string): number | null {
  const raw = new URLSearchParams(search).get("character_id");
  if (raw === null || !/^\d+$/.test(raw)) {
    return null;
  }
  const id = Number(raw);
  return Number.isSafeInteger(id) && id > 0 ? id : null;
}

const initialScreen = screenOf(window.location.pathname);

const current = $state<{
  screen: Screen;
  poseModelId: number | null;
  models3dCharacterId: number | null;
}>({
  screen: initialScreen,
  poseModelId: null,
  models3dCharacterId:
    initialScreen === "models3d"
      ? characterFilterOf(window.location.search)
      : null,
});

/** The screen shown. */
export const router = {
  get screen(): Screen {
    return current.screen;
  },
  /** Optional 3D model ID to pre-select when opening the Pose Editor. */
  get poseModelId(): number | null {
    return current.poseModelId;
  },
  /** Optional character ID filter for the 3D models screen. */
  get models3dCharacterId(): number | null {
    return current.models3dCharacterId;
  },
};

/** Opens the Poses screen with a specific 3D model pre-selected for the Pose Editor. */
export function openPoseEditorWithModel(modelId: number): void {
  current.poseModelId = modelId;
  go("poses");
}

/** Consumes the pending 3D model ID after the Pose Editor reads it. */
export function consumePoseModelId(): number | null {
  const id = current.poseModelId;
  current.poseModelId = null;
  return id;
}

/** Opens the 3D Models screen filtered by `characterId`, preserving it in the URL query. */
export function openModels3dForCharacter(characterId: number): void {
  const target = `${PATHS.models3d}?character_id=${characterId}`;
  window.history.pushState({}, "", target);
  current.models3dCharacterId = characterId;
  current.screen = "models3d";
  window.scrollTo?.(0, 0);
}

/** Updates the character filter in router state and URL query while on the 3D Models screen. */
export function setModels3dCharacterFilter(characterId: number | null): void {
  current.models3dCharacterId = characterId;
  if (current.screen === "models3d") {
    const target =
      characterId === null
        ? PATHS.models3d
        : `${PATHS.models3d}?character_id=${characterId}`;
    window.history.replaceState({}, "", target);
  }
}

/** Shows `screen`, as a new step of the browser's history. */
export function go(screen: Screen): void {
  if (
    screen === current.screen &&
    !(screen === "models3d" && current.models3dCharacterId !== null)
  ) {
    return;
  }
  window.history.pushState({}, "", PATHS[screen]);
  current.models3dCharacterId = null;
  current.screen = screen;
  window.scrollTo?.(0, 0);
}

/** Follows the browser's Back and Forward. */
export function follow(): () => void {
  const moved = () => {
    const next = screenOf(window.location.pathname);
    current.screen = next;
    current.models3dCharacterId =
      next === "models3d" ? characterFilterOf(window.location.search) : null;
  };
  window.addEventListener("popstate", moved);
  return () => window.removeEventListener("popstate", moved);
}

/** Whether `screen` is a desk of the form and the pictures: the gachas or the edits. */
export function onDesk(screen: Screen = current.screen): boolean {
  return screen === "gacha" || screen === "edit";
}
