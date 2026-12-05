// The edit as the page fills it in: a model that edits pictures, the pictures of the shelf it
// is made from in their order, the instruction, how many and the seed; kept in the browser
// between visits, sent, and brought back from the history.
import {
  Refused,
  askEdit,
  askEdits,
  fetchFinal,
  type HistoryEntry,
  type Model,
} from "./api";
import { write } from "./editing";
import { added, bundled, moved, taken } from "./edits";
import { feed } from "./feed.svelte";
import { fields } from "./fields.svelte";
import { editsPictures, models } from "./models.svelte";
import { panels } from "./panels.svelte";
import { sharedLimit } from "./templating";

export const EDIT_STORAGE_KEY = "image-desk:edit";

/** How many pictures an edit makes when nothing else is told, and at most. */
export const EDIT_COUNT = 2;
export const EDIT_MOST = 16;

export interface EditDraft {
  model: string | null;
  /** The other models the same edit is asked of at once, to be laid side by side. */
  also?: string[];
  inputs: number[];
  prompt: string;
  count: number | null;
  seed: number | null;
}

function emptyEdit(): EditDraft {
  return { model: null, inputs: [], prompt: "", count: EDIT_COUNT, seed: null };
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
      count: typeof read.count === "number" ? read.count : EDIT_COUNT,
    };
  } catch {
    return emptyEdit();
  }
}

class EditDesk {
  draft = $state<EditDraft>(kept());
  /** What of the edit cannot be asked for, by what it is of. */
  errors = $state<{ prompt?: string; count?: string; inputs?: string }>({});
  /** Why the desk refused the last edit sent. */
  refused = $state<string | null>(null);
  /** What the page tells of the pictures, such as one more than the model takes. */
  note = $state<string | null>(null);
  sending = $state(false);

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

  /** How many pictures the models chosen take: as many as the one that takes fewest. */
  get limit(): number {
    const model = this.model;
    return model === null
      ? 0
      : sharedLimit(this.models, [
          model.id,
          ...this.others.map((other) => other.id),
        ]);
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

  /** Adds finished picture `id` as the last picture; tells why when it cannot be. */
  add(id: number): boolean {
    const next = added(this.draft.inputs, id, this.limit);
    this.note = next.refused;
    this.draft.inputs = next.inputs;
    return next.refused === null;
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
      this.draft.inputs = this.draft.inputs.filter((one) => one !== id);
      this.note = null;
    }
  }

  move(index: number, step: -1 | 1): void {
    this.draft.inputs = moved(this.draft.inputs, index, step);
  }

  remove(index: number): void {
    this.draft.inputs = taken(this.draft.inputs, index);
    this.note = null;
  }

  /** Sends the edit; the pictures it makes go onto the shelf. */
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
    if (model !== null && this.draft.inputs.length > this.limit) {
      errors.inputs = `このモデルは${this.limit}枚までです`;
    }
    this.errors = errors;
    this.refused = null;
    if (model === null || Object.keys(errors).length > 0) {
      return false;
    }
    this.sending = true;
    try {
      const asked = {
        inputs: [...this.draft.inputs],
        prompt: this.draft.prompt,
        count: count as number,
        ...(this.draft.seed === null ? {} : { seed: this.draft.seed }),
      };
      const others = this.others.map((other) => other.id);
      if (others.length === 0) {
        await askEdit({ model: model.id, ...asked });
      } else {
        await askEdits({ models: [model.id, ...others], ...asked });
      }
      await feed.refresh();
      // the pictures it makes go onto the shelf: shown, where the gachas were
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

  /** Brings `entry` of the history back: its instruction written into the field as typing
   * would, so that the undo takes it back, its model and its pictures, telling of those the
   * shelf no longer has. */
  async recall(entry: HistoryEntry): Promise<void> {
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
    this.draft.inputs = wanted.filter((_, index) => there[index]);
    const gone = wanted
      .map((_, index) => index + 1)
      .filter((_, index) => !there[index]);
    this.note =
      gone.length === 0
        ? null
        : `${gone.join("・")}枚目の絵は棚にもうありません`;
    this.draft.count = entry.count;
    field?.focus();
  }
}

/** The edit of the page. */
export const edit = new EditDesk();
