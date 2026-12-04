// The pictures labels are put on and taken off, from the viewer of one, from what is chosen
// on the shelf or in the album: the dialog of the labels opens over where it was asked, and the
// keys go back there once it closes.
import { tick } from "svelte";

class Labeling {
  /** The pictures the labels are of, while the dialog is open. */
  asked = $state<{ ids: number[] } | null>(null);
  #back: HTMLElement | null = null;

  open(ids: readonly number[]): void {
    this.#back =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    this.asked = { ids: [...ids] };
  }

  close(): void {
    this.asked = null;
    const to = this.#back;
    this.#back = null;
    void tick().then(() => {
      if (to?.isConnected === true) {
        to.focus();
      }
    });
  }
}

/** The labels being put on pictures. */
export const labeling = new Labeling();
