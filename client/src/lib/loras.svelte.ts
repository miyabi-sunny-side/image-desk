// The LoRAs as the server tells of them: read when the page starts, then every while, often
// while one is fetched, so that the progress shows wherever the page is and a fetch the server
// takes up again is seen.
import {
  addLora,
  cancelLora,
  changeLora,
  deleteLora,
  fetchLoras,
  refetchLora,
  type Lora,
} from "./api";

/** How often a fetch running is asked about, and the LoRAs otherwise, in milliseconds. */
export const POLL = 1000;
export const IDLE = 10_000;

export class Loras {
  list = $state<Lora[]>([]);
  /** Whether LoRAs can be installed: the folder of the models of ComfyUI is set. */
  installs = $state(true);
  state = $state<"loading" | "error" | "ready">("loading");
  #timer: ReturnType<typeof setTimeout> | null = null;
  #following = false;

  /** Whether one waits to be fetched or is fetched. */
  get active(): boolean {
    return this.list.some(
      (lora) => lora.state === "waiting" || lora.state === "fetching",
    );
  }

  /** The LoRA being fetched and what share of it came, from 0 to 1, if one is. */
  get fetching(): { lora: Lora; share: number | null } | null {
    const lora = this.list.find((one) => one.state === "fetching");
    if (lora === undefined) {
      return null;
    }
    const progress = lora.progress;
    return {
      lora,
      share:
        progress === null || progress.total <= 0
          ? null
          : Math.min(progress.done / progress.total, 1),
    };
  }

  /** The LoRAs a model of `family` can be drawn with. */
  usable(family: string | null): Lora[] {
    return this.list.filter(
      (lora) =>
        lora.state === "ready" && family !== null && lora.family === family,
    );
  }

  /** The strength a LoRA of `name` is drawn at when none is written (case-insensitive). */
  strengthOf(name: string): number {
    const needle = name.toLowerCase();
    return (
      this.list.find((lora) => lora.name.toLowerCase() === needle)?.strength ??
      1
    );
  }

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

  /** Reads them; while they are followed, again every while, often while one is fetched. */
  async load(): Promise<void> {
    this.#clear();
    try {
      const answer = await fetchLoras();
      this.list = answer.loras;
      this.installs = answer.installs;
      this.state = "ready";
    } catch {
      // what was read stands; only nothing read at all is an error
      if (this.state === "loading") {
        this.state = "error";
      }
    }
    if (this.#following) {
      this.#timer = setTimeout(
        () => void this.load(),
        this.active ? POLL : IDLE,
      );
    }
  }

  /** Does `what`, then reads them again; throws what the desk refused. */
  async #act<T>(what: () => Promise<T>): Promise<T> {
    try {
      return await what();
    } finally {
      await this.load();
    }
  }

  add(asked: { source: string; version?: number; name?: string }) {
    return this.#act(() => addLora(asked));
  }

  cancel(id: number) {
    return this.#act(() => cancelLora(id));
  }

  refetch(id: number) {
    return this.#act(() => refetchLora(id));
  }

  change(id: number, changed: Parameters<typeof changeLora>[1]) {
    return this.#act(() => changeLora(id, changed));
  }

  remove(id: number) {
    return this.#act(() => deleteLora(id));
  }
}

/** Formats a byte count into a human-readable megabyte label. */
export function megabytes(bytes: number): string {
  const value = bytes / 1_000_000;
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} MB`;
}

/** The LoRAs of the page. */
export const loras = new Loras();
