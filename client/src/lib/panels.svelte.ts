// The panels and dialogs the gacha screen opens over or beside its form, and whether each is
// open.

import { fields, type FieldId } from "./fields.svelte";
import { kept } from "./prompting";

class Panels {
  /** The tags by their categories, to choose from. */
  tags = $state(false);
  /** What held the keys when the panel of the tags opened: they go back to it. */
  opener: HTMLElement | null = null;
  /** The history of the prompts, to bring one back. */
  history = $state(false);
  /** A prompt being kept as a set, and the field it came from. */
  saving = $state<{ from: FieldId; body: string } | null>(null);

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
    (to?.isConnected ? to : fields.element())?.focus();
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
