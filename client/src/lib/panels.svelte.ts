// The panels and dialogs the desks open over or beside their form, and whether each is open;
// the panel of the form itself, and which of the pictures are shown beside it.

import { tick } from "svelte";

import { fields, type FieldId } from "./fields.svelte";
import { kept } from "./prompting";

/** Which pictures a desk shows: the gachas with their candidates, or the finished pictures
 * last put on the shelf. */
export type View = "feed" | "shelf";
export type Desk = "gacha" | "edit";

export const SIDE_STORAGE_KEY = "image-desk:side";

function sideKept(): boolean {
  try {
    return window.localStorage.getItem(SIDE_STORAGE_KEY) !== "closed";
  } catch {
    // Storage can be unavailable (private mode).
    return true;
  }
}

class Panels {
  /** The tags by their categories, to choose from. */
  tags = $state(false);
  /** What held the keys when the panel of the tags opened: they go back to it. */
  opener: HTMLElement | null = null;
  /** The history of the prompts, to bring one back. */
  history = $state(false);
  /** A prompt being kept as a set, and the field it came from. */
  saving = $state<{ from: FieldId; body: string } | null>(null);
  /** Whether the form is asked to be shown beside the pictures: kept in the browser. */
  side = $state(sideKept());
  /** The pictures each desk shows: the gachas' their candidates, the edits' the shelf, where
   * what is edited comes from and goes to. */
  views = $state<Record<Desk, View>>({ gacha: "feed", edit: "shelf" });

  /** Whether the form is shown: the words by their categories go into it, so it stays while
   * they are open. */
  get sideShown(): boolean {
    return this.side || this.tags;
  }

  /** Shows the form or puts it away, for the next visit too. */
  showSide(shown: boolean): void {
    this.side = shown;
    try {
      if (shown) {
        window.localStorage.removeItem(SIDE_STORAGE_KEY);
      } else {
        window.localStorage.setItem(SIDE_STORAGE_KEY, "closed");
      }
    } catch {
      // Keeping it is best-effort.
    }
  }

  /** Opens the tags by their categories; the keys go back to `opener` when they close. */
  openTags(opener: HTMLElement | null): void {
    this.opener = opener;
    this.tags = true;
  }

  /** Closes the tags by their categories; the keys go back to what opened them, else to the
   * field used last. */
  closeTags(): void {
    const to = this.opener;
    this.tags = false;
    this.opener = null;
    // once what the words took the place of is shown again
    void tick().then(() => (to?.isConnected ? to : fields.element())?.focus());
  }

  /** Keeps what is chosen in the prompt `from`, or the whole of it, as a set. */
  save(from: FieldId): void {
    const field = fields.element(from);
    if (field === null) {
      return;
    }
    const chosen = field.value.slice(field.selectionStart, field.selectionEnd);
    this.saving = {
      from,
      body: kept(chosen.trim() === "" ? field.value : chosen),
    };
  }
}

export const panels = new Panels();
