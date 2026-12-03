// A stand-in for the desk in the jsdom tests: it answers the routes of the page from what it
// holds, and holds a long poll of the queue until something changes (`bump`).
import { vi } from "vitest";

import type {
  Asked,
  Candidate,
  Final,
  Gacha,
  JobState,
  Model,
} from "./lib/api";

export const MODELS: Model[] = [
  {
    id: "square-turbo",
    family: "anima",
    name: "Square Turbo",
    available: true,
    missing: [],
    recommended: {
      width: 1024,
      height: 1024,
      steps: 10,
      cfg: 1,
      sampler: "euler",
      scheduler: "simple",
    },
    gacha: { cut: 0.4 },
  },
  {
    id: "tall-xl",
    family: "sdxl",
    name: "Tall XL",
    available: true,
    missing: [],
    recommended: {
      width: 1024,
      height: 1344,
      steps: 28,
      cfg: 5,
      sampler: "euler",
      scheduler: "normal",
    },
    gacha: { cut: 0.25 },
  },
];

function json(payload: unknown, status = 200): Response {
  return new Response(JSON.stringify(payload), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function aborted(): Error {
  return new DOMException("aborted", "AbortError");
}

export class FakeDesk {
  gachas: Gacha[] = [];
  finals: Final[] = [];
  revision = 1;
  comfyuiError: string | null = null;
  /** Whether `GET /api/info` fails. */
  infoDown = false;
  /** Whether the queue fails, as a desk that went away. */
  queueDown = false;
  /** What the desk refuses a gacha with, if anything. */
  refuse: string | null = null;
  /** The bodies of what was sent, by method and path. */
  sent: { method: string; path: string; body: unknown }[] = [];
  #polls: (() => void)[] = [];
  #id = 100;

  readonly fetch = vi.fn<typeof fetch>((input, init) =>
    this.#answer(String(input), init ?? {}),
  );

  /** Something changed: the long polls answer. */
  bump(): void {
    this.revision += 1;
    const polls = this.#polls;
    this.#polls = [];
    for (const answer of polls) {
      answer();
    }
  }

  /** A gacha of `count` candidates, held as drawn up to `drawn`, first in the list. */
  gacha(count: number, drawn = count, positive = "a lighthouse"): Gacha {
    const id = (this.#id += 1);
    const gacha: Gacha = {
      id,
      created: Date.now(),
      recipe: {
        model: "square-turbo",
        family: "anima",
        positive,
        negative: "blurry",
        settings: { ...MODELS[0].recommended },
        gacha: { cut: 0.4 },
      },
      candidates: Array.from({ length: count }, (_, at) => ({
        id: (this.#id += 1),
        seed: 1000 + at,
        state: at < drawn ? "done" : "waiting",
        error: null,
        started: null,
        finished: null,
        final: null,
      })),
    };
    this.gachas.unshift(gacha);
    return gacha;
  }

  /** Has candidate `id` be in `state`. */
  set(id: number, state: JobState, error: string | null = null): void {
    for (const gacha of this.gachas) {
      for (const candidate of gacha.candidates) {
        if (candidate.id === id) {
          candidate.state = state;
          candidate.error = error;
        }
      }
    }
    for (const final of this.finals) {
      if (final.id === id) {
        final.state = state;
        final.error = error;
        this.#mark(final);
      }
    }
    this.bump();
  }

  #candidate(id: number): Candidate | undefined {
    return this.gachas
      .flatMap((gacha) => gacha.candidates)
      .find((candidate) => candidate.id === id);
  }

  #mark(final: Final): void {
    const candidate =
      final.candidate === null ? undefined : this.#candidate(final.candidate);
    if (candidate !== undefined) {
      candidate.final = { id: final.id, state: final.state };
    }
  }

  async #answer(url: string, init: RequestInit): Promise<Response> {
    const method = init.method ?? "GET";
    const { pathname, searchParams } = new URL(url, "http://desk");
    const body: unknown =
      typeof init.body === "string" ? JSON.parse(init.body) : undefined;
    if (method !== "GET") {
      this.sent.push({ method, path: pathname, body });
    }
    const limit = Number(searchParams.get("limit") ?? 20);
    const before = Number(searchParams.get("before") ?? Infinity);
    const id = Number(pathname.split("/")[3]);
    const route = `${method} ${pathname.replace(/\/\d+/, "/:id")}`;
    switch (route) {
      case "GET /api/info":
        return this.infoDown
          ? new Response("", { status: 502 })
          : json({
              version: "0.1.0",
              video_desk: false,
              restricted_categories: false,
            });
      case "GET /api/models":
        return json({ comfyui_error: null, models: MODELS });
      case "GET /api/queue":
        return this.#queue(searchParams.get("after"), init.signal);
      case "GET /api/gachas":
        return json({
          gachas: structuredClone(
            this.gachas.filter((gacha) => gacha.id < before).slice(0, limit),
          ),
        });
      case "POST /api/gachas":
        return this.#ask(body as Asked);
      case "POST /api/gachas/:id/cancel": {
        const gacha = this.gachas.find((one) => one.id === id);
        for (const candidate of gacha?.candidates ?? []) {
          if (candidate.state === "waiting" || candidate.state === "running") {
            candidate.state = "cancelled";
          }
        }
        this.bump();
        return json(structuredClone(gacha));
      }
      case "DELETE /api/gachas/:id": {
        const gacha = this.gachas.find((one) => one.id === id);
        this.gachas = this.gachas.filter((one) => one.id !== id);
        for (const final of this.finals) {
          if (final.gacha === gacha?.id) {
            final.gacha = null;
            final.candidate = null;
          }
        }
        this.bump();
        return new Response(null, { status: 204 });
      }
      case "GET /api/finals":
        return json({
          finals: structuredClone(
            this.finals.filter((final) => final.id < before).slice(0, limit),
          ),
        });
      case "GET /api/finals/:id": {
        const final = this.finals.find((one) => one.id === id);
        return final === undefined
          ? json({ error: "no finished picture" }, 404)
          : json(structuredClone(final));
      }
      case "POST /api/finals":
        return this.#askFinal((body as { candidate: number }).candidate);
      case "POST /api/finals/:id/cancel": {
        const final = this.finals.find((one) => one.id === id);
        if (final !== undefined) {
          final.state = "cancelled";
          this.#mark(final);
        }
        this.bump();
        return json(structuredClone(final));
      }
      case "DELETE /api/finals/:id":
        this.finals = this.finals.filter((final) => final.id !== id);
        for (const candidate of this.gachas.flatMap(
          (gacha) => gacha.candidates,
        )) {
          if (candidate.final?.id === id) {
            candidate.final = null;
          }
        }
        this.bump();
        return new Response(null, { status: 204 });
      default:
        return json({ error: `no route ${route}` }, 404);
    }
  }

  async #queue(after: string | null, signal?: AbortSignal | null) {
    if (this.queueDown) {
      throw new TypeError("the desk went away");
    }
    if (after !== null && Number(after) === this.revision) {
      await new Promise<void>((resolve, reject) => {
        this.#polls.push(resolve);
        signal?.addEventListener("abort", () => reject(aborted()));
      });
    }
    return json({
      revision: this.revision,
      running: null,
      waiting: 0,
      comfyui_error: this.comfyuiError,
    });
  }

  #ask(asked: Asked): Response {
    if (this.refuse !== null) {
      return json({ error: this.refuse }, 400);
    }
    const gacha = this.gacha(asked.count, 0, asked.positive);
    gacha.recipe.model = asked.model;
    gacha.recipe.negative = asked.negative;
    gacha.recipe.settings.width = asked.width;
    gacha.recipe.settings.height = asked.height;
    this.bump();
    return json(structuredClone(gacha), 201);
  }

  #askFinal(id: number): Response {
    const candidate = this.#candidate(id);
    if (candidate === undefined) {
      return json({ error: "no candidate" }, 404);
    }
    const gacha = this.gachas.find((one) => one.candidates.includes(candidate));
    const final: Final = {
      id: (this.#id += 1),
      gacha: gacha?.id ?? null,
      candidate: id,
      seed: candidate.seed,
      state: "waiting",
      error: null,
      created: Date.now(),
      started: null,
      finished: null,
      recipe: structuredClone(gacha!.recipe),
    };
    this.finals.unshift(final);
    this.#mark(final);
    this.bump();
    return json(structuredClone(final), 201);
  }
}
