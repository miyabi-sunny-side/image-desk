// What the gacha form holds, and what of it the desk is asked for. The rules mirror those the
// desk checks (src/orders.rs), so that what it would refuse is told before it is sent.
import type { Asked, ControlNetSlot, Model, Recipe } from "./api";

/** The largest seed: the largest whole number JavaScript holds exactly. */
export const SEED_MAX = Number.MAX_SAFE_INTEGER;
export const COUNT_DEFAULT = 25;
const COUNT_MAX = 100;
const SIDE_MIN = 256;
const SIDE_MAX = 2048;
const SIDE_STEP = 16;
const STEPS_MIN = 1;
const STEPS_MAX = 150;
const CFG_MIN = 1.0;
const CFG_MAX = 30.0;

/** The form as it is filled in; a number field left empty is null. */
export interface Draft {
  /** The model the size was taken for. */
  model: string | null;
  positive: string;
  negative: string;
  width: number | null;
  height: number | null;
  count: number | null;
  /** Empty: the desk chooses one. */
  seed: number | null;
  /** Optional sampling steps override; null uses the model's recommended steps. */
  steps: number | null;
  /** Optional classifier-free guidance override; null uses the model's recommended cfg. */
  cfg: number | null;
  /** Optional ControlNet guidance slots (SDXL only). */
  controlnets: ControlNetSlot[];
  /** Linked saved 3D pose id (for SDXL auxiliary tag auto-attachment). */
  pose_id: number | null;
  /** Whether to append the linked pose's auxiliary tags on SDXL runs. */
  apply_pose_tags: boolean;
}

export type Field =
  | "model"
  | "positive"
  | "width"
  | "height"
  | "count"
  | "seed"
  | "steps"
  | "cfg"
  | "controlnets";

export type Checked =
  { asked: Asked } | { errors: Partial<Record<Field, string>> };

export function emptyDraft(): Draft {
  return {
    model: null,
    positive: "",
    negative: "",
    width: null,
    height: null,
    count: COUNT_DEFAULT,
    seed: null,
    steps: null,
    cfg: null,
    controlnets: [],
    pose_id: null,
    apply_pose_tags: true,
  };
}

/** `draft` with the size `model` recommends. */
export function sized(draft: Draft, model: Model): Draft {
  const switched = draft.model !== null && draft.model !== model.id;
  return {
    ...draft,
    model: model.id,
    width: model.recommended.width,
    height: model.recommended.height,
    ...(switched ? { steps: null, cfg: null } : {}),
  };
}

/** The shapes a size is taken in by one press: what each is called, and its width to its
 * height. */
export const SHAPES = [
  { id: "portrait", label: "縦長 2:3", ratio: [2, 3] },
  { id: "square", label: "正方形 1:1", ratio: [1, 1] },
  { id: "landscape", label: "横長 3:2", ratio: [3, 2] },
  { id: "wide", label: "16:9", ratio: [16, 9] },
] as const;

export type ShapeId = (typeof SHAPES)[number]["id"];

/** The sides a shape is taken on: what the models are trained on. */
const SHAPE_STEP = 64;

/** The size of the shape `ratio` (its width to its height) that holds about as many pixels as
 * `base`, the size the model recommends, and no more: its sides on steps of 64, within what
 * the desk draws. */
export function shaped(
  ratio: readonly [number, number],
  base: { width: number; height: number },
): { width: number; height: number } {
  const pixels = base.width * base.height;
  const wide = ratio[0] / ratio[1];
  // a side that lies on a step but for the rounding of the root stays on it
  const side = (long: number) =>
    Math.min(
      SIDE_MAX,
      Math.max(SIDE_MIN, Math.floor((long + 1) / SHAPE_STEP) * SHAPE_STEP),
    );
  return {
    width: side(Math.sqrt(pixels * wide)),
    height: side(Math.sqrt(pixels / wide)),
  };
}

/** Which of the shapes the size `width` by `height` is, for a model that recommends `base`:
 * none for a size of one's own. */
export function shapeOf(
  width: number | null,
  height: number | null,
  base: { width: number; height: number },
): ShapeId | null {
  const found = SHAPES.find((shape) => {
    const size = shaped(shape.ratio, base);
    return size.width === width && size.height === height;
  });
  return found?.id ?? null;
}

/** `draft` with its size turned on its side. */
export function swapped(draft: Draft): Draft {
  return { ...draft, width: draft.height, height: draft.width };
}

/** `draft` filled in from the recipe of a gacha of `count` drawn before; the seed is left to
 * the desk, so that it draws anew. */
export function filled(draft: Draft, recipe: Recipe, count: number): Draft {
  return {
    ...draft,
    model: recipe.model,
    positive: recipe.positive,
    negative: recipe.negative,
    width: recipe.settings.width,
    height: recipe.settings.height,
    count,
    seed: null,
    steps: null,
    cfg: null,
    controlnets: (recipe.controlnets ?? []).map((slot) => ({ ...slot })),
    pose_id: null,
    apply_pose_tags: true,
  };
}

function whole(value: number | null, least: number, most: number): boolean {
  return (
    value !== null && Number.isInteger(value) && value >= least && value <= most
  );
}

function side(value: number | null): boolean {
  return (
    whole(value, SIDE_MIN, SIDE_MAX) && (value as number) % SIDE_STEP === 0
  );
}

/** What `draft` asks for with the model `model`, or what of it cannot be drawn, by field. */
export function check(
  draft: Draft,
  model: string | null,
  family?: string | null,
): Checked {
  const errors: Partial<Record<Field, string>> = {};
  if (model === null) {
    errors.model = "使えるモデルがありません";
  }
  if (draft.positive.trim() === "") {
    errors.positive = "プロンプトを入力してください";
  }
  if (!side(draft.width)) {
    errors.width = `幅は ${SIDE_MIN}〜${SIDE_MAX} の ${SIDE_STEP} の倍数にしてください`;
  }
  if (!side(draft.height)) {
    errors.height = `高さは ${SIDE_MIN}〜${SIDE_MAX} の ${SIDE_STEP} の倍数にしてください`;
  }
  const count = whole(draft.count, 1, COUNT_MAX) ? (draft.count as number) : 1;
  if (!whole(draft.count, 1, COUNT_MAX)) {
    errors.count = `枚数は 1〜${COUNT_MAX} にしてください`;
  }
  // the seeds of the others follow the first one by one
  const seedMax = SEED_MAX - (count - 1);
  if (draft.seed !== null && !whole(draft.seed, 0, seedMax)) {
    errors.seed = `seed は 0〜${seedMax} の整数にしてください`;
  }
  if (draft.steps !== null && !whole(draft.steps, STEPS_MIN, STEPS_MAX)) {
    errors.steps = `ステップ数は ${STEPS_MIN}〜${STEPS_MAX} の整数にしてください`;
  }
  if (
    draft.cfg !== null &&
    (!Number.isFinite(draft.cfg) || draft.cfg < CFG_MIN || draft.cfg > CFG_MAX)
  ) {
    errors.cfg = `CFG は ${CFG_MIN}〜${CFG_MAX} の範囲にしてください`;
  }
  const checksControlnets = family === undefined || family === "sdxl";
  if (
    checksControlnets &&
    draft.controlnets.some(
      (slot) => slot.image_id <= 0 || slot.controlnet === "",
    )
  ) {
    errors.controlnets =
      "制御画像が未選択の ControlNet スロットがあります（画像を選ぶかスロットを削除してください）";
  }
  if (Object.keys(errors).length > 0) {
    return { errors };
  }
  const asked: Asked = {
    model: model as string,
    positive: draft.positive,
    negative: draft.negative,
    width: draft.width as number,
    height: draft.height as number,
    count,
  };
  if (draft.seed !== null) {
    asked.seed = draft.seed;
  }
  if (draft.steps !== null) {
    asked.steps = draft.steps;
  }
  if (draft.cfg !== null) {
    asked.cfg = draft.cfg;
  }
  const activeControlnets = checksControlnets
    ? draft.controlnets.filter(
        (slot) => slot.image_id > 0 && slot.controlnet !== "",
      )
    : [];
  if (activeControlnets.length > 0) {
    asked.controlnets = activeControlnets;
  }
  if (checksControlnets && draft.pose_id !== null) {
    asked.pose_id = draft.pose_id;
    asked.apply_pose_tags = draft.apply_pose_tags;
  }
  return { asked };
}

/** The draft kept as `text`, as far as it can be used; the seed is not kept. */
export function restored(text: string | null): Draft {
  const draft = emptyDraft();
  let kept: unknown;
  try {
    kept = JSON.parse(text ?? "null");
  } catch {
    return draft;
  }
  if (typeof kept !== "object" || kept === null) {
    return draft;
  }
  const from = kept as Record<string, unknown>;
  const text_ = (name: "positive" | "negative") =>
    typeof from[name] === "string" ? (from[name] as string) : draft[name];
  const number = (name: "width" | "height" | "count") =>
    typeof from[name] === "number" ? (from[name] as number) : draft[name];
  const controlnets = Array.isArray(from.controlnets)
    ? from.controlnets.filter(
        (slot): slot is ControlNetSlot =>
          typeof slot === "object" &&
          slot !== null &&
          typeof (slot as ControlNetSlot).controlnet === "string" &&
          typeof (slot as ControlNetSlot).mode === "string" &&
          typeof (slot as ControlNetSlot).image_id === "number" &&
          typeof (slot as ControlNetSlot).strength === "number" &&
          typeof (slot as ControlNetSlot).start_percent === "number" &&
          typeof (slot as ControlNetSlot).end_percent === "number",
      )
    : [];
  return {
    ...draft,
    model: typeof from.model === "string" ? from.model : null,
    positive: text_("positive"),
    negative: text_("negative"),
    width: number("width"),
    height: number("height"),
    count: number("count"),
    steps: typeof from.steps === "number" ? from.steps : null,
    cfg: typeof from.cfg === "number" ? from.cfg : null,
    controlnets,
    pose_id: typeof from.pose_id === "number" ? from.pose_id : null,
    apply_pose_tags:
      typeof from.apply_pose_tags === "boolean" ? from.apply_pose_tags : true,
  };
}
