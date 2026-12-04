// The prompt fields of the gacha form, and the one used last: where words chosen elsewhere go.

export type FieldId = "positive" | "negative";

class Fields {
  /** The field used last. */
  last = $state<FieldId>("positive");
  #elements = new Map<FieldId, HTMLTextAreaElement>();

  /** Keeps `element` as the field `id` while it is there. */
  register(id: FieldId, element: HTMLTextAreaElement | null): void {
    if (element === null) {
      this.#elements.delete(id);
    } else {
      this.#elements.set(id, element);
    }
  }

  element(id: FieldId = this.last): HTMLTextAreaElement | null {
    return this.#elements.get(id) ?? null;
  }
}

/** The prompt fields of the page. */
export const fields = new Fields();
