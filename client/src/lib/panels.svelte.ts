// The panels and dialogs the gacha screen opens over or beside its form, and whether each is
// open.

import { fields, type FieldId } from "./fields.svelte";

class Panels {
  /** The tags by their categories, to choose from. */
  tags = $state(false);
  /** The history of the prompts, to bring one back. */
  history = $state(false);
  /** A prompt being kept as a set, and the field it came from. */
  saving = $state<{ from: FieldId; body: string } | null>(null);

  /** Keeps what is chosen in the prompt `from`, or the whole of it, as a set. */
  save(from: FieldId): void {
    const field = fields.element(from);
    if (field === null) {
      return;
    }
    const chosen = field.value.slice(field.selectionStart, field.selectionEnd);
    this.saving = {
      from,
      body: chosen.trim() === "" ? field.value : chosen,
    };
  }
}

export const panels = new Panels();
