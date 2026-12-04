// The prompt fields of the gacha form, and the one used last: where words chosen elsewhere go.

export type FieldId = "positive" | "negative";

class Fields {
  /** The field used last. */
  last = $state<FieldId>("positive");
  /** What each prompt field holds now, of whichever form shows it. */
  values = $state<Record<FieldId, string>>({ positive: "", negative: "" });
  #elements = new Map<FieldId, HTMLTextAreaElement>();

  /** Keeps `element` as the field `id` while it is there. */
  register(id: FieldId, element: HTMLTextAreaElement | null): void {
    if (element !== null) {
      this.#elements.set(id, element);
    }
  }

  /** Lets `element` go as the field `id`, unless another of the same name took its place: the
   * prompt of the desk shown when the desks change over. */
  release(id: FieldId, element: HTMLTextAreaElement | null): void {
    if (this.#elements.get(id) === element) {
      this.#elements.delete(id);
    }
  }

  element(id: FieldId = this.last): HTMLTextAreaElement | null {
    return this.#elements.get(id) ?? null;
  }
}

/** The prompt fields of the page. */
export const fields = new Fields();
