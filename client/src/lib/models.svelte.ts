import {
  fetchModels,
  type ControlNetModel,
  type Model,
  type Tool,
} from "./api";

export const MODEL_STORAGE_KEY = "image-desk:model";

export type ModelsState = "loading" | "error" | "ready";

/** The models of one family, in the order the catalogs offer them. */
export interface Group {
  family: string;
  label: string;
  models: Model[];
}

/** Known model families, matching backend `prompt::syntax` and LoRA eligibility. */
interface FamilyInfo {
  id: string;
  label: string;
  /** Whether models of this family draw gachas and accept LoRAs. */
  loras: boolean;
  /** Whether the family is prompted in natural language words rather than Danbooru tags. */
  words: boolean;
}

const KNOWN_FAMILIES: readonly FamilyInfo[] = [
  { id: "sdxl", label: "SDXL", loras: true, words: false },
  { id: "anima", label: "Anima", loras: true, words: false },
  { id: "krea2", label: "Krea 2", loras: true, words: true },
  { id: "moss-image", label: "MOSS-Image", loras: true, words: false },
  { id: "minimax-h3-image", label: "H3-Image", loras: false, words: true },
  { id: "p-h3-image", label: "P-Image", loras: false, words: true },
  { id: "qwen-image-2.1", label: "Qwen-Image 2.1", loras: false, words: true },
  { id: "ideogram-4.6", label: "Ideogram 4.6", loras: false, words: true },
];

/** The families in the order they are offered, with the names their makers use. */
export const FAMILIES: [string, string][] = KNOWN_FAMILIES.filter(
  (one) => one.loras,
).map((one) => [one.id, one.label]);

/** Whether models of `family` accept LoRAs. */
export function supportsLoras(family: string | null): boolean {
  return (
    family !== null &&
    KNOWN_FAMILIES.some((one) => one.id === family && one.loras)
  );
}

/** Whether models of `family` are prompted in natural language words rather than Danbooru tags. */
export function isWordsFamily(family: string | null): boolean {
  return (
    family !== null &&
    KNOWN_FAMILIES.some((one) => one.id === family && one.words)
  );
}

/** The family of the model chosen, if one is. */
export function chosenFamily(): string | null {
  return (
    models.list.find((model) => model.id === models.chosen)?.family ?? null
  );
}

/** The name the makers of `family` use. */
export function familyLabel(family: string): string {
  return KNOWN_FAMILIES.find((one) => one.id === family)?.label ?? family;
}

/** Short parenthetical suffix for a disabled `<option>` telling why `model` is unavailable. */
export function modelUnavailableTag(
  model: Pick<Model, "available" | "missing" | "missing_nodes">,
): string {
  if (model.available) {
    return "";
  }
  const hasMissingFiles = model.missing.length > 0;
  const hasMissingNodes = (model.missing_nodes?.length ?? 0) > 0;
  if (hasMissingFiles && hasMissingNodes) {
    return "（未導入・ComfyUI v0.48以降が必要）";
  }
  if (hasMissingNodes) {
    return "（ComfyUI v0.48以降が必要）";
  }
  return "（未導入）";
}

/** Human-readable lines explaining why `model` cannot be used right now. */
export function modelUnavailableReasons(
  model: Pick<Model, "available" | "missing" | "missing_nodes">,
): string[] {
  if (model.available) {
    return [];
  }
  const reasons: string[] = [];
  if (model.missing_nodes !== undefined && model.missing_nodes.length > 0) {
    reasons.push(
      `ComfyUI v0.48 以降が必要です（不足ノード: ${model.missing_nodes.join("、")}）`,
    );
  }
  if (model.missing.length > 0) {
    reasons.push(`未導入ファイル: ${model.missing.join("、")}`);
  }
  return reasons.length > 0 ? reasons : ["ComfyUI に接続できません"];
}

/** `wanted` while it can be drawn with, else the first model that can be; null if none can. */
export function pick(list: Model[], wanted: string | null): string | null {
  const usable = list.filter((model) => model.available && drawsGachas(model));
  return (
    usable.find((model) => model.id === wanted)?.id ?? usable[0]?.id ?? null
  );
}

/** Whether `model` draws gachas: one that edits pictures takes them, and draws no drafts. */
export function drawsGachas(model: Model): boolean {
  return (model.pictures ?? 0) === 0;
}

/** Whether `model` edits pictures. */
export function editsPictures(model: Model): boolean {
  return (model.pictures ?? 0) > 0;
}

/** The models under their families: the known ones first, in their order. */
export function groups(list: Model[]): Group[] {
  const known = FAMILIES.map(([family]) => family);
  const families = [
    ...known,
    ...list
      .map((model) => model.family)
      .filter(
        (family, at, all) =>
          !known.includes(family) && all.indexOf(family) === at,
      ),
  ];
  return families
    .map((family) => ({
      family,
      label: FAMILIES.find(([name]) => name === family)?.[1] ?? family,
      models: list.filter((model) => model.family === family),
    }))
    .filter((group) => group.models.length > 0);
}

const current = $state<{
  state: ModelsState;
  list: Model[];
  comfyuiError: string | null;
  chosen: string | null;
  inpaint: boolean;
  tools: Tool[];
  controlnets: ControlNetModel[];
}>({
  state: "loading",
  list: [],
  comfyuiError: null,
  chosen: null,
  inpaint: false,
  tools: [],
  controlnets: [],
});

/** The models the desk offers and the one chosen to draw with. */
export const models = {
  get state(): ModelsState {
    return current.state;
  },
  get list(): Model[] {
    return current.list;
  },
  /** Why ComfyUI could not tell which files it has, when it could not. */
  get comfyuiError(): string | null {
    return current.comfyuiError;
  },
  /** The model to draw with, or null when none can be drawn with. */
  get chosen(): string | null {
    return current.chosen;
  },
  /** Whether ComfyUI has the nodes an inpaint is drawn with. */
  get inpaint(): boolean {
    return current.inpaint;
  },
  /** The tools that do one thing with a picture of the shelf. */
  get tools(): Tool[] {
    return current.tools;
  },
  /** The ControlNet models offered for SDXL pose/composition control. */
  get controlnets(): ControlNetModel[] {
    return current.controlnets;
  },
};

function kept(): string | null {
  try {
    return window.localStorage.getItem(MODEL_STORAGE_KEY);
  } catch {
    // Storage can be unavailable (private mode).
    return null;
  }
}

let controller: AbortController | undefined;

/** Asks the server for its models; a request still under way is given up for this one. */
export async function loadModels(quietly = false): Promise<void> {
  controller?.abort();
  const mine = new AbortController();
  controller = mine;
  if (!quietly) {
    current.state = "loading";
  }
  try {
    const answer = await fetchModels(mine.signal);
    current.list = answer.models;
    current.comfyuiError = answer.comfyui_error;
    current.inpaint = answer.inpaint === true;
    current.tools = answer.tools ?? [];
    current.controlnets = answer.controlnets ?? [];
    current.chosen = pick(answer.models, current.chosen ?? kept());
    current.state = "ready";
  } catch {
    // asked quietly, what was told stands until an answer comes
    if (mine.signal.aborted || quietly) {
      return;
    }
    current.list = [];
    current.comfyuiError = null;
    current.state = "error";
  }
}

/** How often the models are asked for again while ComfyUI cannot tell its files. */
export const RECHECK = 5000;

/** Asks for the models again, quietly, every while ComfyUI cannot tell its files, until it
 * can; answers with what stops it. */
export function watchComfyui(): () => void {
  const timer = setInterval(() => {
    if (current.comfyuiError !== null) {
      void loadModels(true);
    }
  }, RECHECK);
  return () => clearInterval(timer);
}

/** Chooses the model of `id` to draw with, if it can be, and keeps the choice. */
export function chooseModel(id: string): void {
  current.chosen = pick(current.list, id);
  if (current.chosen !== id) {
    return;
  }
  try {
    window.localStorage.setItem(MODEL_STORAGE_KEY, id);
  } catch {
    // Keeping it is best-effort; the choice holds for this visit.
  }
}
