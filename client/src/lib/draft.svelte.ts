// The gacha form as the page fills it in: kept in the browser between visits but for the
// seed, sized for the model chosen, filled in again from a gacha drawn before, and sent.
import { tick } from "svelte";

import {
  Refused,
  type HistoryEntry,
  type Model,
  type Pose,
  type Recipe,
} from "./api";
import { poseControlNetSlots } from "./ControlNetPanel.svelte";
import { write } from "./editing";
import { feed } from "./feed.svelte";
import { fields } from "./fields.svelte";
import { chooseModel, models } from "./models.svelte";
import { panels } from "./panels.svelte";
import {
  check,
  filled,
  restored,
  shaped,
  sized,
  swapped,
  type Draft,
  type Field,
} from "./form";

export const DRAFT_STORAGE_KEY = "image-desk:draft";

function kept(): string | null {
  try {
    return window.localStorage.getItem(DRAFT_STORAGE_KEY);
  } catch {
    // Storage can be unavailable (private mode).
    return null;
  }
}

class Form {
  draft = $state<Draft>(restored(kept()));
  /** What of the draft cannot be drawn, by field, as the last try to send it found. */
  errors = $state<Partial<Record<Field, string>>>({});
  /** Why the desk refused the last gacha sent. */
  refused = $state<string | null>(null);
  sending = $state(false);
  /** The field of the prompt, to put the keys in. */
  prompt: HTMLTextAreaElement | null = null;

  /** Keeps the draft for the next visit, without its seed. */
  keep(): void {
    try {
      const { seed: _seed, ...draft } = $state.snapshot(this.draft);
      window.localStorage.setItem(DRAFT_STORAGE_KEY, JSON.stringify(draft));
    } catch {
      // Keeping it is best-effort.
    }
  }

  /** Takes the size `model` recommends, once it is chosen: unless the draft holds one
   * taken for it, kept from before or filled in from a gacha of it. */
  fit(model: Model): void {
    if (this.draft.model !== model.id) {
      this.draft = sized(this.draft, model);
    }
  }

  swap(): void {
    this.draft = swapped(this.draft);
  }

  /** Takes the size of the shape `ratio` (its width to its height), at about the pixels of
   * `base`. */
  shape(
    ratio: readonly [number, number],
    base: { width: number; height: number },
  ): void {
    this.draft = { ...this.draft, ...shaped(ratio, base) };
  }

  /** Fills the form in from a gacha of `count` drawn before, with its model, and puts the
   * keys in it. */
  fill(recipe: Recipe, count: number): void {
    const known = models.list.find((one) => one.id === recipe.model);
    const next = filled(this.draft, recipe, count);
    if (known !== undefined) {
      if (
        recipe.settings.steps > 0 &&
        recipe.settings.steps !== known.recommended.steps
      ) {
        next.steps = recipe.settings.steps;
      }
      if (
        recipe.settings.cfg > 0 &&
        Math.abs(recipe.settings.cfg - known.recommended.cfg) > 1e-6
      ) {
        next.cfg = recipe.settings.cfg;
      }
    }
    this.draft = next;
    chooseModel(recipe.model);
    this.errors =
      models.chosen === recipe.model
        ? {}
        : { model: `${recipe.model} は使えません` };
    this.refused = null;
    this.focus();
  }

  /** Brings `entry` of the history back: its prompts written into their fields as typing
   * would, so that the undo takes each back to what it held, and with `whole` the model, size
   * and count it was drawn with last. */
  recall(entry: HistoryEntry, whole: boolean): void {
    for (const [id, text] of [
      ["negative", entry.negative],
      ["positive", entry.positive],
    ] as const) {
      const field = fields.element(id);
      if (field === null) {
        this.draft[id] = text;
      } else if (field.value !== text) {
        write(field, {
          from: 0,
          to: field.value.length,
          insert: text,
          caret: text.length,
        });
      }
    }
    if (whole) {
      const align16 = (side: number) =>
        Math.min(2048, Math.max(256, Math.round(side / 16) * 16));
      // taken for its model, so that choosing it keeps the size
      this.draft = {
        ...this.draft,
        model: entry.model,
        width: align16(entry.width),
        height: align16(entry.height),
        count: entry.count,
        ...(entry.controlnets !== undefined && entry.controlnets.length > 0
          ? { controlnets: entry.controlnets.map((slot) => ({ ...slot })) }
          : {}),
      };
      chooseModel(entry.model);
      this.errors =
        models.chosen === entry.model
          ? {}
          : { model: `${entry.model} は使えません` };
    }
    this.focus();
  }

  focus(): void {
    this.prompt?.focus();
  }

  /** Links a saved 3D pose onto the gacha form: fills OpenPose (+ Depth) ControlNet slots
   * when SDXL ControlNets are installed, and attaches the pose id for SDXL auxiliary tags. */
  applyPose(pose: Pose): void {
    const sdxlModel = models.list.find(
      (one) => one.family === "sdxl" && one.available,
    );
    const currentFamily =
      models.list.find((one) => one.id === models.chosen)?.family ?? null;
    if (currentFamily !== "sdxl" && sdxlModel !== undefined) {
      chooseModel(sdxlModel.id);
    }
    const slots = poseControlNetSlots(pose, models.controlnets);
    this.draft = {
      ...this.draft,
      controlnets: slots,
      pose_id: pose.id,
      apply_pose_tags: true,
    };
  }

  /** Clears the linked pose from the draft (keeping manual ControlNet slots if any). */
  clearPose(): void {
    this.draft = {
      ...this.draft,
      pose_id: null,
      apply_pose_tags: true,
    };
  }

  /** Sends the draft as a gacha of the model `model`, if it can be drawn. */
  async submit(model: string | null): Promise<boolean> {
    if (this.sending) {
      return false;
    }
    const family = models.list.find((one) => one.id === model)?.family ?? null;
    const checked = check(this.draft, model, family);
    if ("errors" in checked) {
      this.errors = checked.errors;
      this.refused = null;
      return false;
    }
    this.errors = {};
    this.refused = null;
    this.sending = true;
    try {
      const gacha = await feed.ask(checked.asked);
      // what was asked for is shown, where the finished pictures were
      panels.views.gacha = "feed";
      void reveal(gacha.id);
      return true;
    } catch (error) {
      this.refused =
        error instanceof Refused ? error.message : "サーバーに接続できません";
      return false;
    } finally {
      this.sending = false;
    }
  }
}

/** Brings gacha `id` into the window where it lies below the form, in one column, and puts the
 * keys on its first cell there: they are not left out of view. */
async function reveal(id: number): Promise<void> {
  await tick();
  if (window.matchMedia?.("(max-width: 1023px)").matches) {
    const gacha = document.querySelector(`[data-gacha="${id}"]`);
    gacha?.scrollIntoView?.({ block: "start" });
    gacha
      ?.querySelector<HTMLElement>("[data-cell]")
      ?.focus({ preventScroll: true });
  }
}

/** The gacha form of the page. */
export const form = new Form();
