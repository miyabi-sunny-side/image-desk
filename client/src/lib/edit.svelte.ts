// The edit workbench state: supports all 6 image processing workflows on `/edit`:
// 1. `instruction` (Qwen-Image / H3-Image / P-Image-OSS multi-image instruction edit)
// 2. `cutout`      (BEN3 foreground cutout with selectable background fill)
// 3. `upscale`     (Kandinsky ImageSR 2x/4x super-resolution with creativity tuning)
// 4. `turnaround`  (MiniMini-H3 360-degree video + multi-angle frame extraction + VGGT)
// 5. `img2img`     (SDXL image-to-image variation + ControlNet + steps/CFG tuning)
// 6. `inpaint`     (SDXL masked region redraw launcher)
import {
  Refused,
  askEdit,
  askEdits,
  askImg2Img,
  createTurnaround,
  fetchFinal,
  type ControlNetSlot,
  type CutoutBackground,
  type Final,
  type HistoryEntry,
  type Model,
  type Pose,
} from "./api";
import { poseControlNetSlots } from "./ControlNetPanel.svelte";
import { write } from "./editing";
import { added, bundled, moved, taken } from "./edits";
import { feed } from "./feed.svelte";
import { fields } from "./fields.svelte";
import { SEED_MAX } from "./form";
import { editsPictures, models } from "./models.svelte";
import { panels } from "./panels.svelte";
import { sizeOf } from "./shelf";
import { sharedLimit } from "./templating";
import { toolByKind, toolFor } from "./tools";
import { working } from "./working.svelte";

export const EDIT_STORAGE_KEY = "image-desk:edit";

/** How many pictures an edit makes when nothing else is told, and at most. */
export const EDIT_COUNT = 2;
export const EDIT_MOST = 16;

export type EditMode =
  "instruction" | "cutout" | "upscale" | "turnaround" | "img2img" | "inpaint";

export const EDIT_MODES: readonly { id: EditMode; label: string }[] = [
  { id: "instruction", label: "指示編集" },
  { id: "cutout", label: "背景透過" },
  { id: "upscale", label: "高解像度" },
  { id: "turnaround", label: "360°回転" },
  { id: "img2img", label: "差分作成" },
  { id: "inpaint", label: "部分修正" },
];

export interface EditDraft {
  model: string | null;
  /** The other models the same edit is asked of at once, to be laid side by side. */
  also?: string[];
  inputs: number[];
  prompt: string;
  width?: number | null;
  height?: number | null;
  count: number | null;
  seed: number | null;
  /** Ideogram 4.6 Magic Prompt toggle (default true). */
  magicPrompt?: boolean;
  /** Ideogram 4.6 Snapback toggle (default true). */
  snapback?: boolean;
}

export interface Img2ImgDraft {
  model: string | null;
  positive: string;
  negative: string;
  denoise: number;
  count: number | null;
  seed: number | null;
  width: number | null;
  height: number | null;
  steps: number | null;
  cfg: number | null;
  controlnets: ControlNetSlot[];
  poseId: number | null;
  applyPoseTags: boolean;
  linkedPose: Pose | null;
  prefilledFrom: number | null;
}

function emptyEdit(): EditDraft {
  return {
    model: null,
    inputs: [],
    prompt: "",
    width: null,
    height: null,
    count: EDIT_COUNT,
    seed: null,
    magicPrompt: true,
    snapback: true,
  };
}

function emptyImg2Img(): Img2ImgDraft {
  return {
    model: null,
    positive: "",
    negative: "",
    denoise: 0.6,
    count: 2,
    seed: null,
    width: null,
    height: null,
    steps: null,
    cfg: null,
    controlnets: [],
    poseId: null,
    applyPoseTags: true,
    linkedPose: null,
    prefilledFrom: null,
  };
}

function roundTo8(n: number): number {
  return Math.min(2048, Math.max(256, Math.round(n / 8) * 8));
}

/** Largest output side supported by an instruction-edit family (mirrors `src/orders.rs`). */
export function editLargestSide(family: string | null | undefined): number {
  switch (family) {
    case "minimax-h3-image":
    case "ideogram-4.6":
      return 4096;
    case "p-h3-image":
      return 2912;
    default:
      return 2048;
  }
}

function kept(): EditDraft {
  try {
    const read = JSON.parse(
      window.localStorage.getItem(EDIT_STORAGE_KEY) ?? "{}",
    ) as Partial<EditDraft>;
    return {
      ...emptyEdit(),
      model: typeof read.model === "string" ? read.model : null,
      also: Array.isArray(read.also)
        ? read.also.filter((id) => typeof id === "string")
        : [],
      inputs: Array.isArray(read.inputs)
        ? read.inputs.filter((id) => Number.isInteger(id))
        : [],
      prompt: typeof read.prompt === "string" ? read.prompt : "",
      width: typeof read.width === "number" ? read.width : null,
      height: typeof read.height === "number" ? read.height : null,
      count: typeof read.count === "number" ? read.count : EDIT_COUNT,
      magicPrompt:
        typeof read.magicPrompt === "boolean" ? read.magicPrompt : true,
      snapback: typeof read.snapback === "boolean" ? read.snapback : true,
    };
  } catch {
    return emptyEdit();
  }
}

class EditDesk {
  mode = $state<EditMode>("instruction");
  draft = $state<EditDraft>(kept());
  cutout = $state<{ background: CutoutBackground; tool: string | null }>({
    background: "transparent",
    tool: null,
  });
  upscale = $state<{ scale: 2 | 4; creativity: number; tool: string | null }>({
    scale: 2,
    creativity: 4,
    tool: null,
  });
  turnaround = $state<{
    frameCount: number | null;
    cutout: boolean;
    runVggt: boolean;
    seed: number | null;
  }>({
    frameCount: 12,
    cutout: false,
    runVggt: false,
    seed: null,
  });
  /** Incremented whenever a turnaround is created so `TurnaroundPanel` refreshes immediately. */
  turnaroundBump = $state(0);
  img2img = $state<Img2ImgDraft>(emptyImg2Img());

  /** What of the edit cannot be asked for, by what it is of. */
  errors = $state<{
    prompt?: string;
    count?: string;
    inputs?: string;
    size?: string;
    seed?: string;
    steps?: string;
    cfg?: string;
    controlnets?: string;
  }>({});
  /** Why the desk refused the last edit sent. */
  refused = $state<string | null>(null);
  /** Status feedback after queuing a non-instruction action. */
  told = $state<string | null>(null);
  /** What the page tells of the pictures, such as one more than the model takes. */
  note = $state<string | null>(null);
  sending = $state(false);

  reset(): void {
    this.mode = "instruction";
    this.draft = emptyEdit();
    this.cutout = { background: "transparent", tool: null };
    this.upscale = { scale: 2, creativity: 4, tool: null };
    this.turnaround = {
      frameCount: 12,
      cutout: false,
      runVggt: false,
      seed: null,
    };
    this.img2img = emptyImg2Img();
    this.errors = {};
    this.refused = null;
    this.told = null;
    this.note = null;
    this.sending = false;
  }

  setMode(next: EditMode): void {
    this.mode = next;
    this.errors = {};
    this.refused = null;
    this.told = null;
    if (panels.tags && next !== "instruction" && next !== "img2img") {
      panels.tags = false;
    }
    if (
      next === "instruction" &&
      this.model !== null &&
      this.draft.inputs.length > this.limit
    ) {
      this.note = `このモデルは${this.limit}枚までです。多い分を外してください`;
    } else {
      this.note = null;
    }
    if (next === "img2img" && this.draft.inputs.length > 0) {
      this.#prefillImg2Img(this.draft.inputs[0]);
    }
  }

  /** The models that edit pictures, and the one chosen if it can be drawn with. */
  get models(): Model[] {
    return models.list.filter(editsPictures);
  }

  get model(): Model | null {
    const usable = this.models.filter((model) => model.available);
    return (
      usable.find((model) => model.id === this.draft.model) ?? usable[0] ?? null
    );
  }

  /** Available SDXL models for `img2img` and `inpaint` modes. */
  get sdxlModels(): Model[] {
    return models.list.filter(
      (model) => model.family === "sdxl" && model.available,
    );
  }

  get sdxlModel(): Model | null {
    const usable = this.sdxlModels;
    return (
      usable.find((model) => model.id === this.img2img.model) ??
      usable[0] ??
      null
    );
  }

  /** The other models the edit is asked of as well: those chosen that can be drawn with,
   * but the model itself. */
  get others(): Model[] {
    const chosen = this.model?.id;
    return this.models.filter(
      (model) =>
        model.available &&
        model.id !== chosen &&
        (this.draft.also ?? []).includes(model.id),
    );
  }

  /** Whether the selected model or any comparison model belongs to Ideogram 4.6. */
  get usesIdeogram46(): boolean {
    return (
      this.model?.family === "ideogram-4.6" ||
      this.others.some((other) => other.family === "ideogram-4.6")
    );
  }

  /** Whether at least one selected Ideogram 4.6 model has Magic Prompt available. */
  get ideogram46SupportsMagicPrompt(): boolean {
    const targets = [
      ...(this.model === null ? [] : [this.model]),
      ...this.others,
    ].filter((one) => one.family === "ideogram-4.6");
    return targets.some((one) => one.magic_prompt !== false);
  }

  /** How many pictures the instruction-edit models chosen take: as many as the one that takes fewest. */
  get limit(): number {
    const model = this.model;
    return model === null
      ? 0
      : sharedLimit(this.models, [
          model.id,
          ...this.others.map((other) => other.id),
        ]);
  }

  /** Maximum input pictures accepted by the currently active edit mode. */
  get activeLimit(): number {
    switch (this.mode) {
      case "instruction":
        return this.limit;
      case "cutout":
      case "upscale":
        return EDIT_MOST;
      case "turnaround":
      case "img2img":
      case "inpaint":
        return 1;
    }
  }

  /** Asks the edit of `id` as well, or no longer. */
  toggleAlso(id: string): void {
    const also = this.draft.also ?? [];
    this.draft.also = also.includes(id)
      ? also.filter((one) => one !== id)
      : [...also, id];
    this.note =
      this.draft.inputs.length > this.limit
        ? `このモデルの組は${this.limit}枚までです。多い分を外してください`
        : null;
  }

  keep(): void {
    try {
      const { seed: _seed, ...draft } = $state.snapshot(this.draft);
      window.localStorage.setItem(EDIT_STORAGE_KEY, JSON.stringify(draft));
    } catch {
      // Keeping it is best-effort.
    }
  }

  choose(id: string): void {
    this.draft.model = id;
    this.note =
      this.draft.inputs.length > this.limit
        ? `このモデルは${this.limit}枚までです。多い分を外してください`
        : null;
  }

  /** Adds finished picture `id` as the last picture of an instruction edit; tells why when it cannot be. */
  add(id: number): boolean {
    const next = added(this.draft.inputs, id, this.limit);
    this.note = next.refused;
    this.draft.inputs = next.inputs;
    return next.refused === null;
  }

  /** Hands picture `id` into whichever edit mode is currently active (`a` key / relay / picker). */
  relay(id: number): boolean {
    this.told = null;
    this.refused = null;
    if (this.mode === "instruction") {
      return this.add(id);
    }
    if (this.mode === "cutout" || this.mode === "upscale") {
      if (this.draft.inputs.includes(id)) {
        this.draft.inputs = this.draft.inputs.filter((one) => one !== id);
        this.note = null;
        return true;
      }
      if (this.draft.inputs.length >= EDIT_MOST) {
        this.note = `一度に頼めるのは${EDIT_MOST}枚までです`;
        return false;
      }
      this.draft.inputs = [...this.draft.inputs, id];
      this.note = null;
      return true;
    }
    // Single-picture modes (`turnaround`, `img2img`, `inpaint`) replace the active input cleanly.
    this.draft.inputs = [id];
    this.note = null;
    if (this.mode === "img2img") {
      this.#prefillImg2Img(id);
    }
    return true;
  }

  #prefillImg2Img(id: number): void {
    if (this.img2img.prefilledFrom === id) {
      return;
    }
    this.img2img.prefilledFrom = id;
    this.img2img.width = null;
    this.img2img.height = null;
    const applyFrom = (found: Final | null) => {
      if (found === null || this.img2img.prefilledFrom !== id) {
        return;
      }
      if (found.recipe?.family === "sdxl") {
        this.img2img.model = found.recipe.model;
        this.img2img.positive = found.recipe.positive;
        this.img2img.negative = found.recipe.negative;
      }
    };
    const cached = feed.finals.find((one) => one.id === id);
    if (cached !== undefined) {
      applyFrom(cached);
    } else {
      void fetchFinal(id)
        .then(applyFrom)
        .catch(() => null);
    }
  }

  applyImg2ImgPose(pose: Pose): void {
    this.img2img.controlnets = poseControlNetSlots(pose, models.controlnets);
    this.img2img.poseId = pose.id;
    this.img2img.applyPoseTags = true;
    this.img2img.linkedPose = pose;
  }

  clearImg2ImgPose(): void {
    this.img2img.poseId = null;
    this.img2img.applyPoseTags = true;
    this.img2img.linkedPose = null;
  }

  /** Puts the pictures of character `name`, `ids` in their order, after the pictures, from
   * the first, up to what the model takes; tells how many were left out. */
  bring(name: string, ids: readonly number[]): void {
    const next = bundled(this.draft.inputs, ids, this.limit);
    this.draft.inputs = next.inputs;
    this.note =
      next.left > 0
        ? `「${name}」の${ids.length}枚中${next.added}枚を入れました。残りの${next.left}枚はこのモデルの${this.limit}枚を超えます`
        : null;
  }

  /** Lets go of finished picture `id`, gone from the shelf, if it is one of the pictures. */
  forget(id: number): void {
    if (this.draft.inputs.includes(id)) {
      const wasFirst = this.draft.inputs[0] === id;
      this.draft.inputs = this.draft.inputs.filter((one) => one !== id);
      this.note = null;
      if (wasFirst && this.mode === "img2img") {
        if (this.draft.inputs.length > 0) {
          this.#prefillImg2Img(this.draft.inputs[0]);
        } else {
          this.img2img.prefilledFrom = null;
        }
      }
    }
  }

  move(index: number, step: -1 | 1): void {
    this.draft.inputs = moved(this.draft.inputs, index, step);
  }

  remove(index: number): void {
    this.draft.inputs = taken(this.draft.inputs, index);
    this.note = null;
  }

  clearInputs(): void {
    this.draft.inputs = [];
    this.note = null;
  }

  /** Dispatches submit for whichever mode is active. */
  async submitActive(oninpaint?: (id: number) => void): Promise<boolean> {
    switch (this.mode) {
      case "instruction":
        return this.submit();
      case "cutout":
        return this.submitCutout();
      case "upscale":
        return this.submitUpscale();
      case "turnaround":
        return this.submitTurnaround();
      case "img2img":
        return this.submitImg2Img();
      case "inpaint": {
        const target = this.draft.inputs[0];
        if (
          target === undefined ||
          !models.inpaint ||
          this.sdxlModel === null
        ) {
          return false;
        }
        oninpaint?.(target);
        return true;
      }
    }
  }

  /** Sends the instruction edit; the pictures it makes go onto the shelf. */
  async submit(): Promise<boolean> {
    if (this.sending) {
      return false;
    }
    const model = this.model;
    const errors: EditDesk["errors"] = {};
    if (this.draft.prompt.trim() === "") {
      errors.prompt = "指示を入力してください";
    }
    const count = this.draft.count;
    if (
      count === null ||
      !Number.isInteger(count) ||
      count < 1 ||
      count > EDIT_MOST
    ) {
      errors.count = `枚数は1から${EDIT_MOST}で入力してください`;
    }
    const w = this.draft.width ?? null;
    const h = this.draft.height ?? null;
    const maxSide = editLargestSide(model?.family);
    const grid = model?.family === "ideogram-4.6" ? 32 : 16;
    if (w !== null || h !== null) {
      if (
        w === null ||
        h === null ||
        !Number.isInteger(w) ||
        !Number.isInteger(h) ||
        w < 256 ||
        h < 256 ||
        w % grid !== 0 ||
        h % grid !== 0 ||
        w * h > maxSide * maxSide
      ) {
        errors.size = `幅と高さは 256 以上・${grid} の倍数・合計 ${maxSide}×${maxSide} 画素以内で両方指定してください`;
      } else if (
        model?.family === "ideogram-4.6" &&
        (w > maxSide || h > maxSide || Math.max(w, h) > Math.min(w, h) * 6)
      ) {
        errors.size = `Ideogram 4.6 は各辺 ${maxSide} 以下・縦横比 6:1 以内で指定してください`;
      }
    }
    if (model !== null && this.draft.inputs.length > this.limit) {
      errors.inputs = `このモデルは${this.limit}枚までです`;
    }
    this.errors = errors;
    this.refused = null;
    this.told = null;
    if (model === null || Object.keys(errors).length > 0) {
      return false;
    }
    this.sending = true;
    try {
      const ideogramOptions = this.usesIdeogram46
        ? {
            ...(this.draft.magicPrompt === false
              ? { magic_prompt: false }
              : {}),
            ...(this.draft.snapback === false ? { snapback: false } : {}),
          }
        : {};
      const asked = {
        inputs: [...this.draft.inputs],
        prompt: this.draft.prompt,
        count: count as number,
        ...(w !== null && h !== null ? { width: w, height: h } : {}),
        ...(this.draft.seed === null ? {} : { seed: this.draft.seed }),
        ...ideogramOptions,
      };
      const others = this.others.map((other) => other.id);
      if (others.length === 0) {
        await askEdit({ model: model.id, ...asked });
      } else {
        await askEdits({ models: [model.id, ...others], ...asked });
      }
      await feed.refresh();
      panels.views.edit = "shelf";
      return true;
    } catch (error) {
      this.refused =
        error instanceof Refused ? error.message : "サーバーに接続できません";
      return false;
    } finally {
      this.sending = false;
    }
  }

  async submitCutout(): Promise<boolean> {
    if (this.sending || working.sending || this.draft.inputs.length === 0) {
      return false;
    }
    const tool =
      (this.cutout.tool !== null
        ? models.tools.find(
            (t) => t.id === this.cutout.tool && t.does === "cutout",
          )
        : null) ?? toolFor(models.tools, "cutout");
    if (tool === null || !tool.available) {
      return false;
    }
    this.refused = null;
    this.told = null;
    const ok = await working.ask(
      "cutout",
      this.draft.inputs,
      "edit",
      this.cutout.background === "transparent"
        ? undefined
        : { background: this.cutout.background },
      tool.id,
    );
    if (working.told !== null) {
      if (working.told.failed) {
        this.refused = working.told.text.replace(/^頼めませんでした:\s*/, "");
      } else {
        this.told = working.told.text;
        panels.views.edit = "shelf";
      }
    }
    return ok;
  }

  async submitUpscale(): Promise<boolean> {
    if (this.sending || working.sending || this.draft.inputs.length === 0) {
      return false;
    }
    const tool =
      (this.upscale.tool !== null
        ? models.tools.find(
            (t) => t.id === this.upscale.tool && t.does === "upscale",
          )
        : null) ?? toolFor(models.tools, "upscale");
    if (tool === null || !tool.available) {
      return false;
    }
    this.refused = null;
    this.told = null;
    const options = {
      ...(this.upscale.scale === 4 ? { scale: 4 as const } : {}),
      ...(this.upscale.creativity !== 4
        ? { creativity: this.upscale.creativity }
        : {}),
    };
    const ok = await working.ask(
      "upscale",
      this.draft.inputs,
      "edit",
      Object.keys(options).length > 0 ? options : undefined,
      tool.id,
    );
    if (working.told !== null) {
      if (working.told.failed) {
        this.refused = working.told.text.replace(/^頼めませんでした:\s*/, "");
      } else {
        this.told = working.told.text;
        panels.views.edit = "shelf";
      }
    }
    return ok;
  }

  async submitTurnaround(): Promise<boolean> {
    if (this.sending) {
      return false;
    }
    const picture = this.draft.inputs[0];
    const tool = toolByKind(models.tools, "minimini-h3-turnaround");
    if (picture === undefined || tool === null || !tool.available) {
      return false;
    }
    const errors: EditDesk["errors"] = {};
    const fc = this.turnaround.frameCount;
    if (fc === null || !Number.isInteger(fc) || fc < 8 || fc > 16) {
      errors.count = "切り出し枚数は 8〜16 の整数にしてください";
    }
    const seed = this.turnaround.seed;
    if (
      seed !== null &&
      (!Number.isInteger(seed) || seed < 0 || seed > SEED_MAX)
    ) {
      errors.seed = `seed は 0〜${SEED_MAX} の整数にしてください`;
    }
    this.errors = errors;
    this.refused = null;
    this.told = null;
    if (Object.keys(errors).length > 0) {
      return false;
    }
    const ben3Ready = models.tools.some(
      (t) => t.kind === "ben3" && t.available,
    );
    const vggtReady = models.tools.some(
      (t) => t.kind === "vggt-geometry" && t.available,
    );
    this.sending = true;
    try {
      const created = await createTurnaround({
        picture,
        frame_count: fc as number,
        cutout: this.turnaround.cutout && ben3Ready,
        run_vggt: this.turnaround.runVggt && vggtReady,
        ...(seed === null ? {} : { seed }),
      });
      this.turnaroundBump += 1;
      this.told = `360°回転 #${created.id} を開始しました（${fc}フレーム）。右の一覧から動画を再生し、好きな角度を棚へ保存できます`;
      return true;
    } catch (error) {
      this.refused =
        error instanceof Refused ? error.message : "サーバーに接続できません";
      return false;
    } finally {
      this.sending = false;
    }
  }

  async submitImg2Img(): Promise<boolean> {
    if (this.sending) {
      return false;
    }
    const picture = this.draft.inputs[0];
    const model = this.sdxlModel;
    if (picture === undefined || model === null) {
      return false;
    }
    const d = this.img2img;
    const errors: EditDesk["errors"] = {};
    if (d.positive.trim() === "") {
      errors.prompt = "プロンプトを入力してください";
    }
    const count = d.count;
    if (
      count === null ||
      !Number.isInteger(count) ||
      count < 1 ||
      count > EDIT_MOST
    ) {
      errors.count = `枚数は 1〜${EDIT_MOST} の整数にしてください`;
    }
    const seedMax =
      SEED_MAX -
      ((count !== null && count >= 1 && count <= EDIT_MOST ? count : 1) - 1);
    if (
      d.seed !== null &&
      (!Number.isInteger(d.seed) || d.seed < 0 || d.seed > seedMax)
    ) {
      errors.seed = `seed は 0〜${seedMax} の整数にしてください`;
    }
    if (d.width !== null || d.height !== null) {
      if (
        d.width === null ||
        d.height === null ||
        !Number.isInteger(d.width) ||
        !Number.isInteger(d.height) ||
        d.width < 256 ||
        d.width > 2048 ||
        d.height < 256 ||
        d.height > 2048 ||
        d.width % 8 !== 0 ||
        d.height % 8 !== 0
      ) {
        errors.size = "幅と高さは 256〜2048 の 8 の倍数にしてください";
      }
    }
    if (
      d.steps !== null &&
      (!Number.isInteger(d.steps) || d.steps < 1 || d.steps > 150)
    ) {
      errors.steps = "ステップ数は 1〜150 の整数にしてください";
    }
    if (
      d.cfg !== null &&
      (!Number.isFinite(d.cfg) || d.cfg < 1 || d.cfg > 30)
    ) {
      errors.cfg = "CFG は 1〜30 の範囲にしてください";
    }
    if (
      d.controlnets.some((slot) => slot.image_id <= 0 || slot.controlnet === "")
    ) {
      errors.controlnets =
        "制御画像が未選択の ControlNet スロットがあります（画像を選ぶかスロットを削除してください）";
    }
    this.errors = errors;
    this.refused = null;
    this.told = null;
    if (Object.keys(errors).length > 0) {
      return false;
    }
    this.sending = true;
    try {
      const activeControlnets = d.controlnets.filter(
        (slot) => slot.image_id > 0 && slot.controlnet !== "",
      );
      await askImg2Img({
        picture,
        model: model.id,
        positive: d.positive,
        negative: d.negative,
        denoise: d.denoise,
        ...(d.width !== null && d.height !== null
          ? { width: d.width, height: d.height }
          : {}),
        count: count as number,
        ...(d.seed === null ? {} : { seed: d.seed }),
        ...(d.steps === null ? {} : { steps: d.steps }),
        ...(d.cfg === null ? {} : { cfg: d.cfg }),
        ...(activeControlnets.length > 0
          ? { controlnets: activeControlnets }
          : {}),
        ...(d.poseId !== null
          ? { pose_id: d.poseId, apply_pose_tags: d.applyPoseTags }
          : {}),
      });
      await feed.refresh();
      panels.views.edit = "shelf";
      this.told = `差分を頼みました（${count}枚）。できた絵は棚に並びます`;
      return true;
    } catch (error) {
      this.refused =
        error instanceof Refused ? error.message : "サーバーに接続できません";
      return false;
    } finally {
      this.sending = false;
    }
  }

  /** Brings `entry` of the history back: its instruction written into the field as typing
   * would, so that the undo takes it back, its model and its pictures, telling of those the
   * shelf no longer has. */
  async recall(entry: HistoryEntry): Promise<void> {
    this.mode = "instruction";
    const field = fields.element("positive");
    if (field === null) {
      this.draft.prompt = entry.positive;
    } else if (field.value !== entry.positive) {
      write(field, {
        from: 0,
        to: field.value.length,
        insert: entry.positive,
        caret: entry.positive.length,
      });
    }
    if (this.models.some((model) => model.id === entry.model)) {
      this.draft.model = entry.model;
    }
    const wanted = entry.inputs ?? [];
    const there = await Promise.all(
      wanted.map((id) =>
        fetchFinal(id).then(
          () => true,
          (error: unknown) =>
            !(error instanceof Refused && error.status === 404),
        ),
      ),
    );
    const gone = wanted
      .map((_, index) => index + 1)
      .filter((_, index) => !there[index]);
    this.draft.inputs = wanted.filter((_, index) => there[index]);
    this.draft.count = entry.count;
    this.note =
      gone.length > 0
        ? `${gone.map((n) => `${n}枚目`).join("・")}の絵は棚にもうありません`
        : null;
    fields.element("positive")?.focus();
  }
}

export const edit = new EditDesk();
