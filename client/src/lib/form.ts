// What the gacha form holds, and what of it the desk is asked for. The rules mirror those the
// desk checks (src/orders.rs), so that what it would refuse is told before it is sent.
import type { Asked, Model, Recipe } from "./api";

/** The largest seed: the largest whole number JavaScript holds exactly. */
export const SEED_MAX = Number.MAX_SAFE_INTEGER;
export const COUNT_DEFAULT = 25;
const COUNT_MAX = 100;
const SIDE_MIN = 256;
const SIDE_MAX = 2048;
const SIDE_STEP = 16;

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
}

export type Field =
  "model" | "positive" | "width" | "height" | "count" | "seed";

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
  };
}

/** `draft` with the size `model` recommends. */
export function sized(draft: Draft, model: Model): Draft {
  return {
    ...draft,
    model: model.id,
    width: model.recommended.width,
    height: model.recommended.height,
  };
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
export function check(draft: Draft, model: string | null): Checked {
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
  return {
    ...draft,
    model: typeof from.model === "string" ? from.model : null,
    positive: text_("positive"),
    negative: text_("negative"),
    width: number("width"),
    height: number("height"),
    count: number("count"),
  };
}
