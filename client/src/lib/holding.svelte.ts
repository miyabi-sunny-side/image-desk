// The holds of the queue as the page makes and lifts them: what is drawn goes on to its end,
// and nothing else begins until the last hold is lifted or runs out. The holds shown follow
// the queue (feed.holds); an answer here is shown at once.
import { holdQueue, releaseQueue } from "./api";
import { feed } from "./feed.svelte";

/** Who the page holds the queue as. */
export const PAGE_BY = "image-desk の画面";

class Holding {
  busy = $state(false);
  /** Why the last hold or lifting could not be done. */
  failed = $state<string | null>(null);

  /** Holds the queue for `reason`, `minutes` long (null until it is lifted). */
  async hold(reason: string, minutes: number | null): Promise<boolean> {
    return this.#do(() => holdQueue(PAGE_BY, reason.trim(), minutes));
  }

  /** Lifts the hold of `by`. */
  async release(by: string): Promise<boolean> {
    return this.#do(() => releaseQueue(by));
  }

  async #do(asked: () => ReturnType<typeof holdQueue>): Promise<boolean> {
    if (this.busy) {
      return false;
    }
    this.busy = true;
    this.failed = null;
    try {
      feed.holds = (await asked()).holds;
      return true;
    } catch (error) {
      this.failed = error instanceof Error ? error.message : String(error);
      return false;
    } finally {
      this.busy = false;
    }
  }
}

/** The holds the page makes and lifts. */
export const holding = new Holding();
