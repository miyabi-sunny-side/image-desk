// The tag dictionary as the server tells of it: read when the page starts and when the settings
// open, then every while, often while a fetch runs, so that its progress shows wherever the page
// is, and a fetch started elsewhere is seen.
import {
  cancelTagFetch,
  deleteTagDictionary,
  fetchTagStatus,
  startTagFetch,
  type TagStatus,
} from "./api";

/** How often a running fetch is asked about, and the dictionary otherwise, in milliseconds. */
export const POLL = 1000;
export const IDLE = 10_000;

export class Dictionary {
  status = $state<TagStatus | null>(null);
  state = $state<"loading" | "error" | "ready">("loading");
  /** Why what was last asked of it could not be done. */
  failure = $state<string | null>(null);

  #timer: ReturnType<typeof setTimeout> | null = null;
  #following = false;

  /** Whether a fetch runs. */
  get running(): boolean {
    return this.status?.fetch.state === "running";
  }

  /** What share of the stage of the running fetch is done, from 0 to 1, if it is told. */
  get share(): number | null {
    const progress = this.status?.fetch;
    if (
      progress === undefined ||
      progress.state !== "running" ||
      progress.total <= 0
    ) {
      return null;
    }
    return Math.min(progress.done / progress.total, 1);
  }

  /** Reads where it stands, and follows a running fetch. */
  start(): void {
    this.#following = true;
    void this.load();
  }

  stop(): void {
    this.#following = false;
    this.#clear();
  }

  #clear(): void {
    if (this.#timer !== null) {
      clearTimeout(this.#timer);
      this.#timer = null;
    }
  }

  /** Reads where it stands; while it is followed, again every while, often while a fetch
   * runs. */
  async load(): Promise<void> {
    this.#clear();
    try {
      this.status = await fetchTagStatus();
      this.state = "ready";
    } catch {
      // what was read stands; only nothing read at all is an error
      if (this.status === null) {
        this.state = "error";
      }
    }
    if (this.#following) {
      this.#timer = setTimeout(
        () => void this.load(),
        this.running ? POLL : IDLE,
      );
    }
  }

  async #act(what: () => Promise<unknown>): Promise<void> {
    this.failure = null;
    try {
      await what();
    } catch (error) {
      this.failure = error instanceof Error ? error.message : String(error);
    }
    await this.load();
  }

  fetch(): Promise<void> {
    return this.#act(startTagFetch);
  }

  cancel(): Promise<void> {
    return this.#act(cancelTagFetch);
  }

  remove(): Promise<void> {
    return this.#act(deleteTagDictionary);
  }
}

/** The tag dictionary of the page. */
export const dictionary = new Dictionary();
