// The gachas and the finished pictures the page shows, kept as the desk has them: read once,
// then again whenever the queue tells of a change (a long poll of `GET /api/queue`).
import {
  askFinal,
  askGacha,
  cancelFinal,
  cancelGacha,
  deleteFinal,
  deleteGacha,
  fetchFinals,
  fetchGachas,
  fetchQueue,
  type Asked,
  type Final,
  type FinalKind,
  type Gacha,
  type Hold,
} from "./api";

/** How many gachas and finished pictures a page of them holds. */
export const GACHA_PAGE = 10;
export const FINAL_PAGE = 12;
/** The most the desk answers at once. */
const MOST = 100;
/** How long to wait before asking a desk that did not answer again, in milliseconds. */
export const AGAIN = 2000;

export type FeedState = "loading" | "error" | "ready";

/** Waits `ms`, or less when `signal` is aborted. */
function pause(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, ms);
    signal.addEventListener("abort", () => {
      clearTimeout(timer);
      resolve();
    });
  });
}

/** `limit` for a list of which `loaded` are shown: what a page holds, and all that are. */
function reach(loaded: number, page: number): number {
  return Math.min(Math.max(loaded, page), MOST);
}

export class Feed {
  state = $state<FeedState>("loading");
  /** The gachas, the last asked for first. */
  gachas = $state<Gacha[]>([]);
  /** Whether there may be older gachas than those shown. */
  moreGachas = $state(false);
  /** The finished pictures of the shelf, the last asked for first, of the kind shown. */
  finals = $state<Final[]>([]);
  /** The kind of finished pictures the shelf shows, all when null. */
  finalKind = $state<FinalKind | null>(null);
  moreFinals = $state(false);
  /** Why ComfyUI cannot be reached, while it cannot. */
  comfyuiError = $state<string | null>(null);
  /** Who holds the queue, why and until when: nothing new is drawn while anyone does. */
  holds = $state<Hold[]>([]);
  /** How many pictures wait in the inbox. */
  inbox = $state(0);
  /** Whether the desk did not answer the last time it was asked for changes. */
  offline = $state(false);
  /** Counts the times the lists were read, for what reads more of the desk on a change. */
  reads = $state(0);
  /** The candidate the keys act on. */
  current = $state<number | null>(null);
  /** The finished picture the keys act on, in its list. */
  currentFinal = $state<number | null>(null);
  /** Why what was last asked of the lists from the page could not be done. */
  failure = $state<string | null>(null);

  #controller: AbortController | null = null;
  #generation = 0;

  /** Reads the lists and follows the changes of the desk, until it is stopped. */
  async start(): Promise<void> {
    this.stop();
    const controller = new AbortController();
    this.#controller = controller;
    this.state = "loading";
    this.failure = null;
    this.offline = false;
    this.current = null;
    this.currentFinal = null;
    try {
      // the revision first: a change while the lists are read is read again
      const status = await fetchQueue(null, controller.signal);
      await this.#read(controller.signal);
      this.comfyuiError = status.comfyui_error;
      this.holds = status.holds ?? [];
      this.inbox = status.inbox ?? 0;
      this.state = "ready";
      void this.#follow(status.revision, controller.signal);
    } catch {
      if (!controller.signal.aborted) {
        this.state = "error";
      }
    }
  }

  stop(): void {
    this.#controller?.abort();
    this.#controller = null;
  }

  /** Reads what is shown again. A failure is left to the next change. */
  async refresh(): Promise<void> {
    const signal = this.#controller?.signal;
    if (signal === undefined || signal.aborted) {
      return;
    }
    try {
      await this.#read(signal);
    } catch {
      // the desk is asked again on the next change
    }
  }

  async #read(signal: AbortSignal): Promise<void> {
    const mine = ++this.#generation;
    const gachaLimit = reach(this.gachas.length, GACHA_PAGE);
    const finalLimit = reach(this.finals.length, FINAL_PAGE);
    const [gachas, finals] = await Promise.all([
      fetchGachas(null, gachaLimit, signal),
      fetchFinals(null, finalLimit, signal, this.finalKind),
    ]);
    // an answer to an older read is left for the newer one
    if (mine !== this.#generation) {
      return;
    }
    this.gachas = gachas;
    this.moreGachas = gachas.length === gachaLimit;
    this.finals = finals;
    this.moreFinals = finals.length === finalLimit;
    this.reads += 1;
  }

  async #follow(revision: number, signal: AbortSignal): Promise<void> {
    while (!signal.aborted) {
      try {
        const status = await fetchQueue(revision, signal);
        this.offline = false;
        this.comfyuiError = status.comfyui_error;
        this.holds = status.holds ?? [];
        this.inbox = status.inbox ?? 0;
        if (status.revision !== revision) {
          revision = status.revision;
          await this.refresh();
        }
      } catch {
        if (signal.aborted) {
          return;
        }
        this.offline = true;
        await pause(AGAIN, signal);
      }
    }
  }

  /** Reads the gachas older than those shown. */
  async moreOfGachas(): Promise<void> {
    const older = await fetchGachas(this.gachas.at(-1)?.id ?? null, GACHA_PAGE);
    const shown = new Set(this.gachas.map((gacha) => gacha.id));
    this.gachas = [
      ...this.gachas,
      ...older.filter((gacha) => !shown.has(gacha.id)),
    ];
    this.moreGachas = older.length === GACHA_PAGE;
  }

  /** Shows the finished pictures of `kind` alone, or all of them. */
  async showKind(kind: FinalKind | null): Promise<void> {
    if (kind === this.finalKind) {
      return;
    }
    this.finalKind = kind;
    this.finals = [];
    this.currentFinal = null;
    await this.refresh();
  }

  /** Reads the finished pictures older than those shown. */
  async moreOfFinals(): Promise<void> {
    const older = await fetchFinals(
      this.finals.at(-1)?.id ?? null,
      FINAL_PAGE,
      undefined,
      this.finalKind,
    );
    const shown = new Set(this.finals.map((final) => final.id));
    this.finals = [
      ...this.finals,
      ...older.filter((final) => !shown.has(final.id)),
    ];
    this.moreFinals = older.length === FINAL_PAGE;
  }

  #replace(gacha: Gacha): void {
    this.gachas = this.gachas.map((shown) =>
      shown.id === gacha.id ? gacha : shown,
    );
  }

  /** Asks for a gacha; it is shown first at once. */
  async ask(asked: Asked): Promise<Gacha> {
    const gacha = await askGacha(asked);
    this.gachas = [
      gacha,
      ...this.gachas.filter((shown) => shown.id !== gacha.id),
    ];
    // the keys go on from the gacha asked for
    this.current = gacha.candidates[0]?.id ?? this.current;
    void this.refresh();
    return gacha;
  }

  async cancel(id: number): Promise<void> {
    this.#replace(await cancelGacha(id));
    void this.refresh();
  }

  async remove(id: number): Promise<void> {
    await deleteGacha(id);
    this.gachas = this.gachas.filter((gacha) => gacha.id !== id);
    void this.refresh();
  }

  /** Asks for the finished picture of candidate `id`; its candidate tells it at once. */
  async askFinal(id: number): Promise<Final> {
    const final = await askFinal(id);
    this.gachas = this.gachas.map((gacha) => ({
      ...gacha,
      candidates: gacha.candidates.map((candidate) =>
        candidate.id === id
          ? { ...candidate, final: { id: final.id, state: final.state } }
          : candidate,
      ),
    }));
    if (!this.finals.some((shown) => shown.id === final.id)) {
      this.finals = [final, ...this.finals];
    }
    void this.refresh();
    return final;
  }

  async cancelFinal(id: number): Promise<void> {
    await cancelFinal(id);
    await this.refresh();
  }

  async removeFinal(id: number): Promise<void> {
    await deleteFinal(id);
    this.failure = null;
    this.finals = this.finals.filter((final) => final.id !== id);
    await this.refresh();
  }

  /** Does `what`, telling why it could not be done in [`failure`] when it could not. */
  async attempt(what: () => Promise<unknown>): Promise<boolean> {
    this.failure = null;
    try {
      await what();
      return true;
    } catch (error) {
      this.failure = error instanceof Error ? error.message : String(error);
      return false;
    }
  }

  /** The gacha candidate `id` is of, and its place in it. */
  find(id: number): { gacha: Gacha; index: number } | null {
    for (const gacha of this.gachas) {
      const index = gacha.candidates.findIndex(
        (candidate) => candidate.id === id,
      );
      if (index >= 0) {
        return { gacha, index };
      }
    }
    return null;
  }
}

/** The lists of the page. */
export const feed = new Feed();
