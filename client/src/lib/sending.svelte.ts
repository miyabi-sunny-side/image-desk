// Pictures of the shelf handed on to video-desk, while it is set: the pictures named, or a
// character's, and where they were asked from. The label chosen last is kept in the browser.
import { tick } from "svelte";

import { desk } from "./desk.svelte";

const LABEL_KEY = "image-desk:video-desk-label";

/** What is handed on: pictures of the shelf, or the pictures of a character. */
export type Handed =
  | { pictures: number[]; character?: undefined; name?: undefined }
  | { character: number; name: string; pictures?: undefined };

class Sending {
  /** What is being handed on, while the dialog is open. */
  asked = $state<Handed | null>(null);
  /** What held the keys when it was asked for, to go back to. */
  #back: HTMLElement | null = null;

  /** Whether pictures are handed on to video-desk here: never told of while not. */
  get on(): boolean {
    return desk.info?.video_desk === true;
  }

  open(handed: Handed): void {
    if (!this.on) {
      return;
    }
    this.#back =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    this.asked = handed;
  }

  /** Closes it; the keys go back to where they were. */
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

  /** The label chosen last, if one was. */
  get kept(): string | null {
    try {
      return window.localStorage.getItem(LABEL_KEY);
    } catch {
      return null;
    }
  }

  keep(label: string): void {
    try {
      window.localStorage.setItem(LABEL_KEY, label);
    } catch {
      // Keeping it is best-effort.
    }
  }
}

/** The pictures handed on to video-desk. */
export const sending = new Sending();
