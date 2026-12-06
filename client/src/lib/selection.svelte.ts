// The pictures chosen on the shelf, to do one thing with them all: while choosing, a press on a
// picture chooses it or lets it go, and the order they were chosen in is kept.
import { toggled } from "./shelf";

class Selection {
  /** Whether the shelf is being chosen from. */
  on = $state(false);
  /** The pictures chosen, in the order they were. */
  ids = $state<number[]>([]);

  /** Chooses `id`, or lets it go when it was chosen; choosing begins with it. */
  toggle(id: number): void {
    this.on = true;
    this.ids = toggled(this.ids, id);
  }

  start(): void {
    this.on = true;
  }

  /** Removes `id` from the current selection when it is deleted elsewhere. */
  forget(id: number): void {
    this.ids = this.ids.filter((one) => one !== id);
  }

  /** Stops choosing, letting go of what was chosen. */
  stop(): void {
    this.on = false;
    this.ids = [];
  }
}

/** What is chosen on the shelf. */
export const selection = new Selection();
