// A stand-in for the desk in the Vitest DOM tests: it answers the routes of the page from what it
// holds, and holds a long poll of the queue until something changes (`bump`).
import { vi } from "vitest";

import type {
  AlbumEntry,
  Asked,
  Candidate,
  Character,
  ControlNetModel,
  ControlNetSlot,
  InboxItem,
  Label,
  Flow,
  Pose,
  Run,
  Template,
  Hold,
  Tool,
  ToolWork,
  Final,
  Gacha,
  HistoryEntry,
  Lora,
  LoraSearchModel,
  LoraSearchResult,
  JobState,
  Model,
  Model3d,
  SetCategory,
  TagDetail,
  TagProgress,
  TagStatus,
  TagValues,
  ToolOptions,
  Turnaround,
} from "./lib/api";
import { quoteItem } from "./lib/prompting";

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
    id: "plain-krea",
    family: "krea2",
    name: "Plain Krea",
    available: true,
    missing: [],
    recommended: {
      width: 1024,
      height: 1024,
      steps: 8,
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
  {
    id: "two-edit",
    family: "p-h3-image",
    name: "Two Edit",
    available: true,
    missing: [],
    recommended: {
      width: 1024,
      height: 1024,
      steps: 8,
      cfg: 1,
      sampler: "euler",
      scheduler: "simple",
    },
    gacha: { cut: 0.4 },
    pictures: 2,
  },
  {
    id: "many-edit",
    family: "minimax-h3-image",
    name: "Many Edit",
    available: true,
    missing: [],
    recommended: {
      width: 1024,
      height: 1024,
      steps: 8,
      cfg: 1,
      sampler: "euler",
      scheduler: "simple",
    },
    gacha: { cut: 0.4 },
    pictures: 16,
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

/** What a prompt is written with when `lora` is chosen, as the server writes it. */
function written(lora: Lora): string {
  return [
    `<lora:${lora.name}:${lora.strength}>`,
    ...lora.trained_words.map((word) => quoteItem(word)),
  ].join(", ");
}

/** The romaji of the readings of the stand-in's tags. */
const ROMAJI: Record<string, string> = {
  あかがみ: "akagami",
  ちょうはつ: "chouhatsu",
  えがお: "egao",
  ゆうやけ: "yuuyake",
};

/** The tags of the stand-in's dictionary: a name, its Japanese name, reading and slot. */
const TAGS: [string, string, string, string][] = [
  ["red_hair", "赤髪", "あかがみ", "appearance:hair"],
  ["long_hair", "長髪", "ちょうはつ", "appearance:hair"],
  ["smile", "笑顔", "えがお", "pose:expression"],
  ["sunset", "夕焼け", "ゆうやけ", "scenery:setting"],
];

function progress(more: Partial<TagProgress> = {}): TagProgress {
  return {
    state: "idle",
    stage: null,
    source: null,
    done: 0,
    total: 0,
    error: null,
    started: null,
    finished: null,
    ...more,
  };
}

export class FakeDesk {
  gachas: Gacha[] = [];
  finals: Final[] = [];
  controlnets: ControlNetModel[] = [];
  poses: Pose[] = [];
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
  /** Where the tag dictionary stands, as the stand-in tells it. */
  tagStatus: TagStatus = {
    installed: null,
    latest: "1-abc",
    current: false,
    restricted_categories: false,
    sources: [
      {
        name: "taxonomy",
        url: "https://example.com/taxonomy.parquet",
        sha256: "0".repeat(64),
        size: 1,
        license: "CC BY 4.0",
        home: "https://example.com/taxonomy",
      },
    ],
    fetch: progress(),
  };
  /** The user's overrides, the last changed first. */
  own: { name: string; values: TagValues }[] = [];
  /** Tags of the dictionary besides the stand-in's own: a name, its Japanese name, reading and
   * slot. */
  more: [string, string, string, string][] = [];
  /** The user's prompt sets, the last changed first. */
  sets: {
    id: number;
    label: string;
    reading: string | null;
    body: string;
    category?: SetCategory;
  }[] = [];
  /** The history of the prompts, the last used first. */
  history: HistoryEntry[] = [];
  /** The LoRAs, the last added first, and whether more can be installed. */
  loras: Lora[] = [];
  installs = true;
  /** Whether the key of Civitai is kept. */
  civitaiKey = false;
  /** Custom handler or result for `GET /api/loras/search`. */
  loraSearch:
    | ((
        params: URLSearchParams,
        signal?: AbortSignal | null,
      ) =>
        | LoraSearchResult
        | { status: number; error: string; needs_key?: boolean }
        | Promise<
            | LoraSearchResult
            | { status: number; error: string; needs_key?: boolean }
          >)
    | null = null;
  /** Recorded `GET /api/loras/search` query strings. */
  loraSearches: string[] = [];
  /** Why the next gachas are refused, if they are. */
  refusing: string | null = null;
  /** Whether an LLM converts prompts, and why it fails when it does. */
  llm = false;
  converting: string | null = null;
  /** Whether the models that edit pictures can be drawn with. */
  editsAvailable = true;
  /** Additional models appended to `MODELS` for targeted tests. */
  extraModels: Model[] = [];
  /** Recorded edit requests (`POST /api/edits` and `POST /api/edits/many`). */
  editRequests: { path: string; body: Record<string, unknown> }[] = [];
  /** Why a picture brought is refused, when one is. */
  importRefusal: string | null = null;
  /** Whether ComfyUI has the nodes an inpaint is drawn with. */
  inpaint = true;
  /** The characters, the last changed first. */
  characters: Character[] = [];
  /** The 3D character models, newest first. */
  models3d: Model3d[] = [];
  /** The 360-degree turnarounds, newest first. */
  turnarounds: Turnaround[] = [];
  /** The tools that do one thing with a picture of the shelf. */
  tools: Tool[] = [
    {
      id: "sample-sr",
      kind: "kandinsky-imagesr",
      does: "upscale",
      name: "Sample SR",
      available: true,
      missing: [],
      nodes: true,
    },
    {
      id: "sample-cut",
      kind: "ben3",
      does: "cutout",
      name: "Sample Cut",
      available: true,
      missing: [],
      nodes: true,
    },
  ];
  /** Who holds the queue. */
  holds: Hold[] = [];
  /** The album: the pictures in it, the last put in first, with their labels' ids. */
  album: { id: number; added: number; labels: number[] }[] = [];
  labels: Label[] = [];
  /** The pictures other tools handed in, in the order they came. */
  inbox: InboxItem[] = [];
  /** The templates of edits, the flows of them and their runs, the last first. */
  templates: Template[] = [];
  flows: Flow[] = [];
  runs: Run[] = [];

  /** Has a picture of the shelf of `kind`, drawn, first in the list. */
  shelved(kind: "gacha" | "edit" | "import", more: Partial<Final> = {}): Final {
    const id = (this.#id += 1);
    const final: Final = {
      id,
      kind,
      gacha: null,
      candidate: null,
      seed: kind === "import" ? 0 : 7,
      state: "done",
      error: null,
      created: Date.now(),
      started: null,
      finished: null,
      width: 1024,
      height: 768,
      name: kind === "import" ? "brought.png" : null,
      recipe:
        kind === "import"
          ? null
          : {
              model: kind === "edit" ? "many-edit" : "square-turbo",
              family: kind === "edit" ? "minimax-h3-image" : "anima",
              positive: kind === "edit" ? "make it night" : "a lighthouse",
              negative: "",
              settings: { ...MODELS[0].recommended },
              gacha: kind === "edit" ? null : { cut: 0.4 },
              ...(kind === "edit" ? { inputs: [] } : {}),
            },
      ...more,
    };
    this.finals.unshift(final);
    return final;
  }

  /** Has a LoRA of `given`, ready to be drawn with unless it says otherwise. */
  lora(given: Partial<Lora> & { name: string }): Lora {
    const lora: Lora = {
      id: Math.max(0, ...this.loras.map((one) => one.id)) + 1,
      title: "Sample Style",
      version: "v1",
      site: "https://civitai.example",
      model_id: 100,
      version_id: 200,
      base_model: "SDXL 1.0",
      family: "sdxl",
      trained_words: [],
      strength: 1,
      size: 85_000_000,
      state: "ready",
      error: null,
      progress: null,
      preview: null,
      created: 1,
      updated: 1,
      insert: "",
      ...given,
    };
    lora.insert = written(lora);
    this.loras = [lora, ...this.loras.filter((one) => one.id !== lora.id)];
    return lora;
  }

  /** Has a character of `given`, holding the pictures `pictures` of the shelf. */
  character(
    given: Partial<Character> & { name: string },
    pictures: number[] = [],
  ): Character {
    const character: Character = {
      id: Math.max(0, ...this.characters.map((one) => one.id)) + 1,
      reading: null,
      memo: "",
      tags: "",
      description: "",
      created: 1,
      updated: 1,
      pictures: pictures.map((id) => this.#held(id, "")),
      ...given,
    };
    this.characters = [character, ...this.characters];
    return character;
  }

  #held(id: number, role: string): Character["pictures"][number] {
    const final = this.finals.find((one) => one.id === id);
    return {
      id,
      role,
      width: final?.width ?? 1024,
      height: final?.height ?? 1024,
      picture: `/api/finals/${id}/picture`,
      small: `/api/finals/${id}/small`,
    };
  }

  /** The routes of the characters. */
  #persons(route: string, id: number, body: unknown): Response | null {
    const fold = (name: string) => name.toLowerCase().replace(/[\s_]+/g, "_");
    const character = this.characters.find((one) => one.id === id);
    switch (route) {
      case "GET /api/characters":
        return json({ characters: structuredClone(this.characters) });
      case "GET /api/characters/:id":
        return character === undefined
          ? json({ error: `there is no character ${id}` }, 404)
          : json(structuredClone(character));
      case "POST /api/characters":
      case "PATCH /api/characters/:id": {
        const given = body as Partial<
          Omit<Character, "pictures"> & {
            pictures: { id: number; role?: string }[];
          }
        >;
        const editing = route.startsWith("PATCH") ? id : null;
        if (editing !== null && character === undefined) {
          return json({ error: `there is no character ${id}` }, 404);
        }
        const name = given.name ?? character?.name ?? "";
        if (
          this.characters.some(
            (one) => fold(one.name) === fold(name) && one.id !== editing,
          )
        ) {
          return json(
            { error: `name: another character is named ${name}` },
            409,
          );
        }
        if (/[a-z]/i.test(given.reading ?? "")) {
          return json({ error: "reading: write it in kana" }, 400);
        }
        for (const picked of given.pictures ?? []) {
          // as the desk does, what it does not know of a picture is refused
          const unknown = Object.keys(picked).find(
            (field) => field !== "id" && field !== "role",
          );
          if (unknown !== undefined) {
            return json({ error: `pictures: unknown field ${unknown}` }, 400);
          }
          const final = this.finals.find((one) => one.id === picked.id);
          if (final === undefined) {
            return json(
              { error: `pictures: there is no finished picture ${picked.id}` },
              404,
            );
          }
          if (final.state !== "done") {
            return json(
              {
                error: `pictures: picture ${picked.id} is ${final.state}, not drawn`,
              },
              409,
            );
          }
        }
        const kept: Character = {
          ...(character ?? {
            id: Math.max(0, ...this.characters.map((one) => one.id)) + 1,
            reading: null,
            memo: "",
            tags: "",
            description: "",
            created: 2,
            pictures: [],
          }),
          name,
          ...(given.reading === undefined
            ? {}
            : { reading: given.reading === "" ? null : given.reading }),
          ...(given.memo === undefined ? {} : { memo: given.memo }),
          ...(given.tags === undefined ? {} : { tags: given.tags }),
          ...(given.description === undefined
            ? {}
            : { description: given.description }),
          ...(given.pictures === undefined
            ? {}
            : {
                pictures: given.pictures.map((picked) =>
                  this.#held(picked.id, picked.role ?? ""),
                ),
              }),
          updated: 2,
        } as Character;
        this.characters = [
          kept,
          ...this.characters.filter((one) => one.id !== kept.id),
        ];
        return json(structuredClone(kept), editing === null ? 201 : 200);
      }
      case "DELETE /api/characters/:id":
        this.characters = this.characters.filter((one) => one.id !== id);
        return new Response(null, { status: 204 });
      default:
        return null;
    }
  }

  /** Has a label named `name` on `ids` of the shelf, which are in the album. */
  labeled(name: string, ids: number[] = []): Label {
    const label: Label = {
      id: Math.max(0, ...this.labels.map((one) => one.id)) + 1,
      name,
      reading: null,
      count: 0,
      created: 1,
      updated: 1,
    };
    this.labels = [...this.labels, label];
    for (const id of ids) {
      this.#inAlbum(id).labels.push(label.id);
    }
    return label;
  }

  /** Has picture `id` in the album. */
  #inAlbum(id: number) {
    let entry = this.album.find((one) => one.id === id);
    if (entry === undefined) {
      entry = { id, added: Date.now() + this.album.length, labels: [] };
      this.album = [entry, ...this.album];
    }
    return entry;
  }

  /** Has a picture handed in by `sender`. */
  handIn(sender: string, more: Partial<InboxItem> = {}): InboxItem {
    const id = Math.max(0, ...this.inbox.map((one) => one.id)) + 1;
    const item: InboxItem = {
      id,
      sender,
      note: "",
      source: null,
      name: null,
      width: 640,
      height: 480,
      received: 1,
      picture: `/api/inbox/${id}/picture`,
      small: `/api/inbox/${id}/small`,
      ...more,
    };
    this.inbox = [...this.inbox, item];
    return item;
  }

  /** `final` as the desk tells it: with its album, its labels by their names and where it
   * is fetched. */
  told(final: Final): Final {
    const entry = this.album.find((one) => one.id === final.id);
    return {
      ...structuredClone(final),
      album: entry !== undefined,
      added: entry?.added ?? null,
      labels: (entry?.labels ?? [])
        .map((label) => ({
          id: label,
          name: this.labels.find((one) => one.id === label)?.name ?? "",
        }))
        .sort((a, b) => a.name.localeCompare(b.name)),
      picture: `/api/finals/${final.id}/picture`,
      small: `/api/finals/${final.id}/small`,
    };
  }

  #entry(id: number): AlbumEntry | null {
    const entry = this.album.find((one) => one.id === id);
    const final = this.finals.find((one) => one.id === id);
    return entry === undefined || final === undefined ? null : this.told(final);
  }

  /** The routes of the album, its labels and the inbox. */
  #keeping(
    route: string,
    pathname: string,
    url: URL,
    body: unknown,
  ): Response | null {
    const parts = pathname.split("/");
    const id = Number(parts[3]);
    const label = Number(parts[5]);
    const counted = () =>
      this.labels.map((one) => ({
        ...one,
        count: this.album.filter((entry) => entry.labels.includes(one.id))
          .length,
      }));
    const fold = (name: string) =>
      name
        .trim()
        .toLowerCase()
        .replace(/[\s_]+/g, "_");
    switch (route.replace(/\/labels\/\d+$/, "/labels/:label")) {
      case "GET /api/labels":
        return json({ labels: counted(), album: this.album.length });
      case "POST /api/labels":
      case "PUT /api/labels/:id": {
        const given = body as { name: string; reading?: string };
        const editing = route.startsWith("PUT") ? id : null;
        if (given.name.trim() === "") {
          return json({ error: "name: it is empty" }, 400);
        }
        if (
          this.labels.some(
            (one) => fold(one.name) === fold(given.name) && one.id !== editing,
          )
        ) {
          return json(
            { error: `name: another label is named ${given.name}` },
            409,
          );
        }
        if (editing !== null) {
          const known = this.labels.find((one) => one.id === editing)!;
          known.name = given.name;
          known.reading = given.reading ?? null;
          return json(structuredClone(known));
        }
        const made = this.labeled(given.name);
        made.reading = given.reading ?? null;
        return json(structuredClone(made), 201);
      }
      case "DELETE /api/labels/:id":
        this.labels = this.labels.filter((one) => one.id !== id);
        for (const entry of this.album) {
          entry.labels = entry.labels.filter((one) => one !== id);
        }
        return new Response(null, { status: 204 });
      case "GET /api/album": {
        const wanted = (url.searchParams.get("labels") ?? "")
          .split(",")
          .filter((one) => one !== "")
          .map(Number);
        const offset = Number(url.searchParams.get("offset") ?? 0);
        const limit = Number(url.searchParams.get("limit") ?? 50);
        const all = [...this.album]
          .sort((a, b) => b.added - a.added)
          .filter((entry) => wanted.every((one) => entry.labels.includes(one)))
          .map((entry) => this.#entry(entry.id))
          .filter((entry): entry is AlbumEntry => entry !== null);
        return json({
          pictures: all.slice(offset, offset + limit),
          total: all.length,
          offset,
          limit,
        });
      }
      case "GET /api/album/:id": {
        const entry = this.#entry(id);
        return entry === null
          ? json({ error: `picture ${id} is not in the album` }, 404)
          : json(entry);
      }
      case "PUT /api/album/:id":
        this.#inAlbum(id);
        return json(this.#entry(id));
      case "DELETE /api/album/:id":
        this.album = this.album.filter((one) => one.id !== id);
        return new Response(null, { status: 204 });
      case "PUT /api/album/:id/labels/:label": {
        if (!this.labels.some((one) => one.id === label)) {
          return json({ error: `there is no label ${label}` }, 404);
        }
        const entry = this.#inAlbum(id);
        if (!entry.labels.includes(label)) {
          entry.labels.push(label);
        }
        return json(this.#entry(id));
      }
      case "DELETE /api/album/:id/labels/:label": {
        const entry = this.album.find((one) => one.id === id);
        if (entry !== undefined) {
          entry.labels = entry.labels.filter((one) => one !== label);
        }
        return json(this.#entry(id));
      }
      case "GET /api/inbox":
        return json({
          count: this.inbox.length,
          items: structuredClone(this.inbox),
        });
      case "POST /api/inbox/:id/take": {
        const item = this.inbox.find((one) => one.id === id);
        if (item === undefined) {
          return json({ error: `there is no picture ${id} in the inbox` }, 404);
        }
        const asked = body as { album?: boolean; labels?: number[] };
        this.inbox = this.inbox.filter((one) => one.id !== id);
        const final = this.shelved("import", {
          name: item.name ?? item.sender,
          width: item.width,
          height: item.height,
        });
        if (asked.album === true || (asked.labels ?? []).length > 0) {
          this.#inAlbum(final.id).labels.push(...(asked.labels ?? []));
        }
        this.bump();
        return json(structuredClone(final), 201);
      }
      case "DELETE /api/inbox/:id":
        this.inbox = this.inbox.filter((one) => one.id !== id);
        this.bump();
        return new Response(null, { status: 204 });
      default:
        return null;
    }
  }

  /** Has a template of `given`. */
  template(given: Partial<Template> & { name: string }): Template {
    const template: Template = {
      id: Math.max(0, ...this.templates.map((one) => one.id)) + 1,
      reading: null,
      model: "many-edit",
      prompt: "make it evening",
      references: [],
      count: 2,
      tool: null,
      tool_id: null,
      created: 1,
      updated: 1,
      ...given,
    };
    this.templates = [template, ...this.templates];
    return template;
  }

  /** Has a flow of the templates `steps`. */
  flow(name: string, steps: number[]): Flow {
    const flow: Flow = {
      id: Math.max(0, ...this.flows.map((one) => one.id)) + 1,
      name,
      reading: null,
      steps: steps.map((id) => ({
        template: id,
        name: this.templates.find((one) => one.id === id)?.name ?? "",
      })),
      created: 1,
      updated: 1,
    };
    this.flows = [flow, ...this.flows];
    return flow;
  }

  /** The edit template `template` makes of picture `picture`: `count` pictures. */
  #applied(template: Template, picture: number, count: number) {
    const tool = template.tool;
    const model = MODELS.find((one) => one.id === template.model);
    const recipe = {
      model: tool === null ? (model?.id ?? "") : (template.tool_id ?? tool),
      family: tool === null ? (model?.family ?? null) : null,
      positive: template.prompt,
      negative: "",
      settings: { ...MODELS[0].recommended },
      gacha: null,
      inputs: [picture, ...template.references],
      ...(tool === null ? {} : { tool }),
    };
    const made = Array.from({ length: count }, () =>
      this.shelved("edit", { state: "waiting", recipe }),
    );
    return { id: (this.#id += 1), created: Date.now(), recipe, finals: made };
  }

  /** Run `run` as it is told: a picture deleted from the shelf since is told so. */
  #told(run: Run): Run {
    const gone = (id: number) => !this.finals.some((one) => one.id === id);
    return {
      ...structuredClone(run),
      picture_deleted: gone(run.picture),
      steps: run.steps.map((step) => ({
        ...structuredClone(step),
        picture_deleted: step.picture !== null && gone(step.picture),
      })),
    };
  }

  /** The routes of the templates, the flows and their runs. */
  #templating(route: string, id: number, body: unknown): Response | null {
    const template = this.templates.find((one) => one.id === id);
    switch (route) {
      case "GET /api/templates":
        return json({ templates: structuredClone(this.templates) });
      case "POST /api/templates":
      case "PUT /api/templates/:id": {
        const given = body as Partial<Template> & { name: string };
        const editing = route.startsWith("PUT") ? id : null;
        if (
          this.templates.some(
            (one) => one.name === given.name && one.id !== editing,
          )
        ) {
          return json(
            { error: `name: another template is named ${given.name}` },
            409,
          );
        }
        const kept: Template = {
          id:
            editing ?? Math.max(0, ...this.templates.map((one) => one.id)) + 1,
          name: given.name,
          reading: given.reading ?? null,
          model: given.model ?? null,
          prompt: given.prompt ?? "",
          references: given.references ?? [],
          count: given.tool === undefined ? (given.count ?? 1) : 1,
          tool: given.tool ?? null,
          tool_id: given.tool_id ?? null,
          created: 2,
          updated: 2,
        };
        this.templates = [
          kept,
          ...this.templates.filter((one) => one.id !== kept.id),
        ];
        return json(structuredClone(kept), editing === null ? 201 : 200);
      }
      case "DELETE /api/templates/:id": {
        const taking = this.flows
          .filter((flow) => flow.steps.some((step) => step.template === id))
          .map((flow) => flow.name);
        if (taking.length > 0) {
          return json(
            {
              error: `template ${id} is a step of the flows ${taking.join(", ")}`,
            },
            409,
          );
        }
        this.templates = this.templates.filter((one) => one.id !== id);
        return new Response(null, { status: 204 });
      }
      case "POST /api/templates/:id/apply": {
        if (template === undefined) {
          return json({ error: `there is no template ${id}` }, 404);
        }
        const asked = body as { picture: number };
        const made = this.#applied(template, asked.picture, template.count);
        this.bump();
        return json(made, 201);
      }
      case "GET /api/flows":
        return json({ flows: structuredClone(this.flows) });
      case "POST /api/flows":
      case "PUT /api/flows/:id": {
        const given = body as {
          name: string;
          reading?: string;
          steps: number[];
        };
        const editing = route.startsWith("PUT") ? id : null;
        if (
          this.flows.some(
            (one) => one.name === given.name && one.id !== editing,
          )
        ) {
          return json(
            { error: `name: another flow is named ${given.name}` },
            409,
          );
        }
        const flow = this.flow(given.name, given.steps);
        if (editing !== null) {
          flow.id = editing;
          this.flows = [
            flow,
            ...this.flows.filter((one) => one !== flow && one.id !== editing),
          ];
        }
        return json(structuredClone(flow), editing === null ? 201 : 200);
      }
      case "DELETE /api/flows/:id":
        this.flows = this.flows.filter((one) => one.id !== id);
        return new Response(null, { status: 204 });
      case "POST /api/flows/:id/runs": {
        const flow = this.flows.find((one) => one.id === id);
        if (flow === undefined) {
          return json({ error: `there is no flow ${id}` }, 404);
        }
        const asked = body as { picture: number };
        const first = this.templates.find(
          (one) => one.id === flow.steps[0].template,
        )!;
        const made = this.#applied(first, asked.picture, 1);
        const run: Run = {
          id: Math.max(0, ...this.runs.map((one) => one.id)) + 1,
          flow: flow.id,
          name: flow.name,
          picture: asked.picture,
          picture_deleted: false,
          state: "running",
          error: null,
          steps: flow.steps.map((step, index) => {
            const template = this.templates.find(
              (one) => one.id === step.template,
            );
            return {
              template: step.template,
              name: step.name,
              does: template?.tool ?? "edit",
              model: template?.model ?? template?.tool_id ?? "",
              edit: index === 0 ? made.id : null,
              picture: null,
              picture_deleted: false,
              state: index === 0 ? "waiting" : "pending",
            };
          }),
          created: 1,
          updated: 1,
        };
        this.runs = [run, ...this.runs];
        this.bump();
        return json(structuredClone(run), 201);
      }
      case "GET /api/runs":
        return json({ runs: this.runs.map((run) => this.#told(run)) });
      case "DELETE /api/runs/:id": {
        const run = this.runs.find((one) => one.id === id);
        if (run === undefined) {
          return json({ error: `there is no run ${id}` }, 404);
        }
        if (run.state === "running") {
          return json({ error: `run ${id} is going: cancel it first` }, 409);
        }
        this.runs = this.runs.filter((one) => one.id !== id);
        return new Response(null, { status: 204 });
      }
      case "POST /api/runs/:id/cancel": {
        const run = this.runs.find((one) => one.id === id);
        if (run === undefined) {
          return json({ error: `there is no run ${id}` }, 404);
        }
        if (run.state === "running") {
          run.state = "cancelled";
          for (const step of run.steps) {
            if (step.state !== "done") {
              step.state = step.state === "pending" ? "skipped" : "cancelled";
            }
          }
        }
        this.bump();
        return json(this.#told(run));
      }
      case "POST /api/edits/many": {
        const asked = body as {
          models: string[];
          inputs: number[];
          prompt: string;
          width?: number;
          height?: number;
          count: number;
          magic_prompt?: boolean;
          snapback?: boolean;
        };
        this.editRequests.push({
          path: "/api/edits/many",
          body: structuredClone(asked),
        });
        const allModels = [...MODELS, ...this.extraModels];
        const edits = asked.models.map((model) => {
          const found = allModels.find((one) => one.id === model)!;
          const edit_options =
            found.family === "ideogram-4.6" &&
            (asked.magic_prompt === false || asked.snapback === false)
              ? {
                  ...(asked.magic_prompt === false
                    ? { magic_prompt: false }
                    : {}),
                  ...(asked.snapback === false ? { snapback: false } : {}),
                }
              : undefined;
          const recipe = {
            model: found.id,
            family: found.family,
            positive: asked.prompt,
            negative: "",
            settings: {
              ...found.recommended,
              ...(asked.width === undefined ? {} : { width: asked.width }),
              ...(asked.height === undefined ? {} : { height: asked.height }),
            },
            gacha: null,
            inputs: [...asked.inputs],
            ...(edit_options === undefined ? {} : { edit_options }),
          };
          const made = Array.from({ length: asked.count }, () =>
            this.shelved("edit", { state: "waiting", recipe }),
          );
          return {
            id: (this.#id += 1),
            created: Date.now(),
            recipe,
            finals: made,
          };
        });
        this.bump();
        return json({ edits }, 201);
      }
      default:
        return null;
    }
  }

  /** The routes of the tools and of the holds of the queue. */
  #tooling(route: string, body: unknown, url: URL): Response | null {
    const standing = () =>
      json({
        held: this.holds.length > 0,
        holds: structuredClone(this.holds),
        making: 0,
        queued: 0,
        idle: true,
      });
    switch (route.replace(/\/frames\/\d+\/save$/, "/frames/:idx/save")) {
      case "POST /api/upscales":
      case "POST /api/cutouts": {
        const work: ToolWork = route.endsWith("upscales")
          ? "upscale"
          : "cutout";
        const asked = body as {
          picture: number;
          tool?: string;
          background?: ToolOptions["background"];
          scale?: 2 | 4;
          creativity?: number;
        };
        const tool = this.tools.find(
          (one) => one.does === work && (asked.tool ?? one.id) === one.id,
        );
        if (tool === undefined) {
          return json(
            {
              error: `tool: there is no tool in the catalogs that does the ${work}`,
            },
            400,
          );
        }
        if (!tool.available) {
          return json(
            { error: `tool: ComfyUI lacks ${tool.missing.join(", ")}` },
            400,
          );
        }
        const source = this.finals.find((one) => one.id === asked.picture);
        if (source === undefined) {
          return json(
            { error: `picture: no picture ${asked.picture} is on the shelf` },
            404,
          );
        }
        const [width, height] = [source.width ?? 1024, source.height ?? 1024];
        const scale = work === "upscale" ? (asked.scale ?? 2) : 1;
        if (width * scale > 8192 || height * scale > 8192) {
          return json(
            {
              error: `picture: it is ${width}x${height}, which the ${work} makes ${width * scale}x${height * scale}, larger than a picture of the shelf: 8192 a side and 40000000 pixels at most`,
            },
            400,
          );
        }
        const toolOptions: ToolOptions = {
          ...(work === "cutout" &&
          asked.background !== undefined &&
          asked.background !== "transparent"
            ? { background: asked.background }
            : {}),
          ...(work === "upscale" && asked.scale === 4 ? { scale: 4 } : {}),
          ...(work === "upscale" &&
          asked.creativity !== undefined &&
          asked.creativity !== 4
            ? { creativity: asked.creativity }
            : {}),
        };
        const recipe = {
          model: tool.id,
          family: null,
          positive: "",
          negative: "",
          settings: {
            width: width * scale,
            height: height * scale,
            steps: 0,
            cfg: 0,
            sampler: "",
            scheduler: "",
          },
          gacha: null,
          inputs: [asked.picture],
          tool: work,
          ...(Object.keys(toolOptions).length > 0
            ? { tool_options: toolOptions }
            : {}),
        };
        const made = this.shelved("edit", {
          state: "waiting",
          width: width * scale,
          height: height * scale,
          recipe,
        });
        this.bump();
        return json(
          { id: (this.#id += 1), created: Date.now(), recipe, finals: [made] },
          201,
        );
      }
      case "GET /api/turnarounds":
        return json({ turnarounds: structuredClone(this.turnarounds) });
      case "POST /api/turnarounds": {
        const asked = body as {
          picture: number;
          frame_count?: number;
          cutout?: boolean;
          run_vggt?: boolean;
          seed?: number;
        };
        const now = Math.floor(Date.now() / 1000);
        const created: Turnaround = {
          id: (this.#id += 1),
          source_picture: asked.picture,
          state: "waiting",
          video_file: null,
          frames: [],
          frame_count: asked.frame_count ?? 12,
          cutout: asked.cutout ?? false,
          run_vggt: asked.run_vggt ?? false,
          seed: asked.seed ?? 42,
          vggt_state: "idle",
          vggt_cameras_file: null,
          vggt_pointcloud_file: null,
          error: null,
          created: now,
          updated: now,
        };
        this.turnarounds = [created, ...this.turnarounds];
        return json(structuredClone(created), 202);
      }
      case "POST /api/turnarounds/:id/frames/:idx/save": {
        const parts = url.pathname.split("/");
        const taId = Number(parts[3]);
        const idx = Number(parts[5]);
        const ta = this.turnarounds.find((one) => one.id === taId);
        if (ta === undefined) {
          return json({ error: `turnaround ${taId} not found` }, 404);
        }
        if (ta.state !== "done" || idx < 0 || idx >= ta.frames.length) {
          return json({ error: "frame not ready" }, 409);
        }
        const saved = this.shelved("import", {
          name: `turnaround-${taId}-frame-${idx + 1}.png`,
        });
        this.bump();
        return json(structuredClone(saved), 201);
      }
      case "PUT /api/hold": {
        const asked = body as {
          by: string;
          reason: string;
          minutes: number | null;
        };
        if (asked.reason.trim() === "") {
          return json({ error: "reason: it is empty" }, 400);
        }
        const now = Math.floor(Date.now() / 1000);
        const before = this.holds.find((one) => one.by === asked.by);
        const hold = {
          by: asked.by,
          reason: asked.reason,
          since_unix: before?.since_unix ?? now,
          until_unix: asked.minutes === null ? null : now + asked.minutes * 60,
        };
        this.holds = [...this.holds.filter((one) => one.by !== asked.by), hold];
        this.bump();
        return standing();
      }
      case "DELETE /api/hold": {
        const by = url.searchParams.get("by");
        this.holds =
          by === null ? [] : this.holds.filter((one) => one.by !== by);
        this.bump();
        return standing();
      }
      default:
        return null;
    }
  }

  /** Has the history hold three prompts, the last used first. */
  remembered(): void {
    const entry = (
      id: number,
      positive: string,
      model: string,
      [width, height, count]: number[],
      uses: number,
    ): HistoryEntry => ({
      id,
      positive,
      negative: "",
      model,
      width,
      height,
      count,
      seed: id,
      uses,
      first_used: 1_000 * id,
      last_used: 2_000 * id,
      gacha: null,
      picture: null,
    });
    this.history = [
      entry(3, "sky, sea, lighthouse", "square-turbo", [1024, 1024, 25], 3),
      entry(
        2,
        "a quiet street at dusk, lamps",
        "plain-krea",
        [1216, 832, 4],
        1,
      ),
      entry(1, "red hair, smile, ocean", "square-turbo", [832, 1216, 8], 2),
    ];
  }
  /** Lookups held until they are let go, by what was typed. */
  #waits = new Map<string, Promise<void>>();

  /** Holds the answer to a search of the history for `typed` until what this returns is
   * called. */
  holdHistory(typed: string): () => void {
    return this.hold(`history:${typed}`);
  }

  /** Holds the answer to a lookup of `typed` until what this returns is called. */
  hold(typed: string): () => void {
    let release!: () => void;
    this.#waits.set(
      typed,
      new Promise<void>((resolve) => {
        release = resolve;
      }),
    );
    return () => release();
  }

  /** Has the dictionary be in use: the latest when `current`. */
  installed(current: boolean): void {
    this.tagStatus.installed = {
      version: current ? "1-abc" : "0-old",
      built: Date.now(),
      tags: 152648,
    };
    this.tagStatus.current = current;
  }

  /** Has the fetch be where `more` says. */
  fetching(more: Partial<TagProgress>): void {
    this.tagStatus.fetch = progress(more);
  }

  /** The tags of the dictionary, while there is one. */
  #dictionary(): [string, string, string, string][] {
    return this.tagStatus.installed === null ? [] : [...TAGS, ...this.more];
  }

  #detail(name: string): TagDetail | null {
    const known = [...TAGS, ...this.more].find(([tag]) => tag === name);
    const own = this.own.find((one) => one.name === name)?.values ?? null;
    if (known === undefined && own === null) {
      return null;
    }
    const dictionary =
      known === undefined || this.tagStatus.installed === null
        ? null
        : { ja: known[1], reading: known[2], slot: known[3] };
    return {
      kind: "tag",
      name,
      type: dictionary === null ? "custom" : "general",
      category: (own?.slot ?? dictionary?.slot ?? "other:custom").split(":")[0],
      slot: own?.slot ?? dictionary?.slot ?? "other:custom",
      posts: 1000,
      ja: own?.ja ?? dictionary?.ja ?? null,
      reading: own?.reading ?? dictionary?.reading ?? null,
      overridden: own !== null,
      aliases: [],
      ja_more: [],
      dictionary,
      override: own,
    };
  }

  /** How the stand-in reads a prompt and what a family is sent: tags by their names, weights
   * as `(x:w)` alone. */
  #read(prompt: string, weights: boolean, family = "sdxl") {
    const items = prompt
      .split(",")
      .map((part) => part.trim())
      .filter((part) => part !== "")
      .map((part) => {
        const named = /^<lora:([^:>]+)(?::([^>]*))?>$/.exec(part);
        if (named !== null) {
          const lora = this.loras.find((one) => one.name === named[1]);
          const strength =
            named[2] === undefined ? (lora?.strength ?? 1) : Number(named[2]);
          const problem =
            lora === undefined
              ? "missing"
              : lora.state !== "ready"
                ? "not_ready"
                : lora.family === null
                  ? "undecided"
                  : lora.family !== family
                    ? "other_family"
                    : Math.abs(strength) > 5
                      ? "strength"
                      : undefined;
          return {
            kind: "lora",
            text: part,
            name: named[1],
            weight: 1,
            break: false,
            strength,
            ...(problem === undefined ? {} : { problem }),
          };
        }
        const weighted = /^\((.*):([\d.]+)\)$/.exec(part);
        const text = weighted?.[1] ?? part;
        const name = text.replace(/ /g, "_");
        const known =
          TAGS.some(([tag]) => tag === name) &&
          this.tagStatus.installed !== null;
        return {
          kind: known ? "tag" : "text",
          text,
          ...(known ? { name, type: "general" } : {}),
          weight: weighted ? Number(weighted[2]) : 1,
          break: false,
        };
      });
    const sent = items
      .filter((item) => item.kind !== "lora")
      .map((item) =>
        weights && item.weight !== 1
          ? `(${item.text}:${item.weight})`
          : item.text,
      )
      .join(", ");
    return {
      items,
      sent,
      weights_left_out: !weights && items.some((item) => item.weight !== 1),
    };
  }

  /** The routes of the prompt sets and the history. */
  #kept(
    route: string,
    id: number,
    searchParams: URLSearchParams,
    body: unknown,
    signal?: AbortSignal | null,
  ): Response | Promise<Response> | null {
    const at = (time: number) => ({ created: time, updated: time });
    const lora = this.loras.find((one) => one.id === id);
    switch (route) {
      case "GET /api/loras":
        return json({
          installs: this.installs,
          loras: structuredClone(this.loras),
        });
      case "GET /api/loras/search": {
        this.loraSearches.push(searchParams.toString());
        if (this.loraSearch !== null) {
          const handler = this.loraSearch;
          const finish = (
            out:
              | LoraSearchResult
              | { status: number; error: string; needs_key?: boolean },
          ) =>
            "status" in out
              ? json(
                  {
                    error: out.error,
                    ...(out.needs_key ? { needs_key: true } : {}),
                  },
                  out.status,
                )
              : json(out);
          const result = handler(searchParams, signal);
          return result instanceof Promise
            ? result.then(finish)
            : finish(result);
        }
        const items: LoraSearchModel[] = [];
        return json({
          items,
          next_cursor: null,
          has_key: this.civitaiKey,
        });
      }
      case "POST /api/loras": {
        const asked = body as { source: string; name?: string };
        if (!this.installs) {
          return json({ error: "no comfyui_models is set" }, 409);
        }
        if (!/\d/.test(asked.source)) {
          return json({ error: "the source names no LoRA" }, 400);
        }
        const versionMatch = /modelVersionId=(\d+)/.exec(asked.source);
        const made = this.lora({
          name: asked.name ?? `sample_${this.loras.length + 1}`,
          version_id:
            versionMatch === null ? undefined : Number(versionMatch[1]),
          state: "waiting",
          trained_words: ["soft light"],
        });
        return json(made, 201);
      }
      case "PATCH /api/loras/:id": {
        const changed = body as Partial<Lora>;
        if (
          changed.name !== undefined &&
          this.loras.some((one) => one.name === changed.name && one.id !== id)
        ) {
          return json({ error: "the name is taken" }, 409);
        }
        return json(this.lora({ ...lora!, ...changed }));
      }
      case "POST /api/loras/:id/cancel":
        return json(this.lora({ ...lora!, state: "stopped", progress: null }));
      case "POST /api/loras/:id/fetch":
        return json(this.lora({ ...lora!, state: "waiting", error: null }));
      case "DELETE /api/loras/:id":
        this.loras = this.loras.filter((one) => one.id !== id);
        return new Response(null, { status: 204 });
      case "GET /api/civitai":
        return json({ key: this.civitaiKey });
      case "PUT /api/civitai/key":
        this.civitaiKey = true;
        return new Response(null, { status: 204 });
      case "DELETE /api/civitai/key":
        this.civitaiKey = false;
        return new Response(null, { status: 204 });
      case "GET /api/sets": {
        const category = searchParams.get("category");
        const list = this.sets
          .map((set) => ({
            ...set,
            category: set.category ?? ("other" as SetCategory),
            ...at(1),
          }))
          .filter((set) => category === null || set.category === category);
        return json({ sets: list });
      }
      case "POST /api/sets/seed": {
        const defaults: {
          label: string;
          reading: string;
          body: string;
          category: SetCategory;
        }[] = [
          {
            label: "バストアップ",
            reading: "ばすとあっぷ",
            body: "upper body, looking at viewer",
            category: "composition",
          },
          {
            label: "ピースサイン",
            reading: "ぴーすさいん",
            body: "peace sign, smile",
            category: "pose",
          },
          {
            label: "アニメ塗り",
            reading: "あにめぬり",
            body: "anime coloring, cel shading",
            category: "style",
          },
        ];
        let added = 0;
        let skipped = 0;
        for (const preset of defaults) {
          if (
            this.sets.some(
              (set) => set.label.toLowerCase() === preset.label.toLowerCase(),
            )
          ) {
            skipped += 1;
          } else {
            const nextId = Math.max(0, ...this.sets.map((one) => one.id)) + 1;
            this.sets = [{ id: nextId, ...preset }, ...this.sets];
            added += 1;
          }
        }
        return json({ added, skipped });
      }
      case "POST /api/sets":
      case "PUT /api/sets/:id": {
        const given = body as {
          label: string;
          reading?: string;
          body: string;
          category?: SetCategory;
        };
        const editing = route.startsWith("PUT") ? id : null;
        if (
          this.sets.some(
            (set) => set.label === given.label && set.id !== editing,
          )
        ) {
          return json({ error: "another set has the label" }, 409);
        }
        const set = {
          id: editing ?? Math.max(0, ...this.sets.map((one) => one.id)) + 1,
          label: given.label,
          reading: given.reading ?? null,
          body: given.body,
          category: given.category ?? ("other" as SetCategory),
        };
        this.sets = [set, ...this.sets.filter((one) => one.id !== set.id)];
        return json({ ...set, ...at(2) }, editing === null ? 201 : 200);
      }
      case "DELETE /api/sets/:id":
        this.sets = this.sets.filter((one) => one.id !== id);
        return new Response(null, { status: 204 });
      case "GET /api/history": {
        const words = (searchParams.get("q") ?? "")
          .toLowerCase()
          .split(/\s+/)
          .filter((word) => word !== "");
        const kind = searchParams.get("kind");
        const found = this.history.filter(
          (entry) =>
            (kind === null || (entry.kind ?? "gacha") === kind) &&
            words.every((word) =>
              `${entry.positive} ${entry.negative}`
                .toLowerCase()
                .includes(word),
            ),
        );
        const offset = Number(searchParams.get("offset") ?? "0");
        const limit = Number(searchParams.get("limit") ?? "30");
        return json({ history: found.slice(offset, offset + limit) });
      }
      case "DELETE /api/history/:id":
        this.history = this.history.filter((entry) => entry.id !== id);
        return new Response(null, { status: 204 });
      default:
        return null;
    }
  }

  #tags(
    route: string,
    searchParams: URLSearchParams,
    body: unknown,
  ): Response | null {
    const name = searchParams.get("name") ?? "";
    switch (route) {
      case "GET /api/tags/dictionary":
        return json(structuredClone(this.tagStatus));
      case "POST /api/prompts/preview": {
        const asked = body as {
          model: string;
          positive: string;
          negative: string;
        };
        const family =
          MODELS.find((model) => model.id === asked.model)?.family ?? "sdxl";
        const weights = family === "sdxl" || family === "anima";
        return json({
          model: asked.model,
          family,
          weights,
          positive: this.#read(asked.positive, weights, family),
          negative: this.#read(asked.negative, weights, family),
        });
      }
      case "POST /api/tags/dictionary/fetch":
        if (this.tagStatus.fetch.state === "running") {
          return json({ error: "a fetch runs" }, 409);
        }
        this.fetching({
          state: "running",
          stage: "fetching",
          source: "taxonomy",
        });
        return json(structuredClone(this.tagStatus), 202);
      case "POST /api/tags/dictionary/cancel":
        this.fetching({ state: "stopped" });
        return json(structuredClone(this.tagStatus));
      case "DELETE /api/tags/dictionary":
        this.tagStatus.installed = null;
        this.tagStatus.current = false;
        return new Response(null, { status: 204 });
      case "GET /api/tags/suggest": {
        const typed = (searchParams.get("q") ?? "").toLowerCase();
        const words = typed.replace(/[ _]+/g, "_");
        const found = this.#dictionary()
          .filter(
            ([tag, ja, reading]) =>
              tag.includes(words) ||
              ja.includes(typed) ||
              reading.includes(typed) ||
              ROMAJI[reading]?.startsWith(typed),
          )
          .map(([tag]) => ({
            ...this.#detail(tag)!,
            matched: "name",
            insert: tag.replace(/_/g, " "),
          }));
        const sets = this.sets
          .filter(
            (set) =>
              set.label.toLowerCase().startsWith(typed) ||
              (set.reading ?? "").startsWith(typed),
          )
          .map((set) => ({
            kind: "set",
            id: set.id,
            label: set.label,
            reading: set.reading,
            matched: "label",
            insert: set.body,
          }));
        const family = MODELS.find(
          (model) => model.id === searchParams.get("model"),
        )?.family;
        const usable = this.loras
          .filter(
            (lora) =>
              family !== undefined &&
              lora.state === "ready" &&
              lora.family === family &&
              lora.name.startsWith(typed),
          )
          .map((lora) => ({
            kind: "lora",
            id: lora.id,
            name: lora.name,
            title: lora.title,
            strength: lora.strength,
            insert: lora.insert,
          }));
        // a family prompted with tags is given the tags, one with words the description
        const tagged = ["sdxl", "anima", "moss-image", undefined].includes(
          family,
        );
        const persons = this.characters
          .filter(
            (one) =>
              one.name.toLowerCase().startsWith(typed) ||
              (one.reading ?? "").startsWith(typed),
          )
          .slice(0, 5)
          .map((one) => ({
            kind: "character",
            id: one.id,
            name: one.name,
            reading: one.reading,
            matched: one.name.toLowerCase().startsWith(typed)
              ? "name"
              : "reading",
            insert:
              (tagged ? one.tags : one.description) ||
              (tagged ? one.description : one.tags),
          }));
        return json({
          suggestions: [...sets, ...persons, ...usable, ...found],
        });
      }
      case "GET /api/tags/entry": {
        const detail = this.#detail(name);
        return detail === null
          ? json({ error: `there is no tag ${name}` }, 404)
          : json(detail);
      }
      case "GET /api/tags/categories": {
        const slots = new Map<string, number>();
        for (const [, , , slot] of this.#dictionary()) {
          slots.set(slot, (slots.get(slot) ?? 0) + 1);
        }
        const categories = new Map<string, { id: string; count: number }[]>();
        for (const [slot, count] of slots) {
          const category = slot.split(":")[0];
          categories.set(category, [
            ...(categories.get(category) ?? []),
            { id: slot, count },
          ]);
        }
        return json({
          categories: [...categories].map(([id, held]) => ({
            id,
            count: held.reduce((sum, one) => sum + one.count, 0),
            slots: held,
          })),
        });
      }
      case "GET /api/tags": {
        const slot = searchParams.get("slot");
        const category = searchParams.get("category");
        const typed = (searchParams.get("q") ?? "").toLowerCase();
        const offset = Number(searchParams.get("offset") ?? "0");
        const limit = Number(searchParams.get("limit") ?? "50");
        const held = this.#dictionary().filter(
          ([tag, ja, reading, of]) =>
            (slot === null ? of.startsWith(`${category}:`) : of === slot) &&
            (typed === "" ||
              tag.includes(typed.replace(/ /g, "_")) ||
              ja.includes(typed) ||
              reading.includes(typed)),
        );
        return json({
          tags: held.slice(offset, offset + limit).map(([tag]) => ({
            ...this.#detail(tag)!,
            insert: tag.replace(/_/g, " "),
          })),
          total: held.length,
        });
      }
      case "GET /api/tags/overrides":
        return json({
          overrides: this.own.map((one) => this.#detail(one.name)),
        });
      case "PUT /api/tags/overrides": {
        const given = body as { name: string } & Partial<TagValues>;
        if (
          given.reading !== undefined &&
          !/^[ぁ-んァ-ンー]+$/.test(given.reading ?? "")
        ) {
          return json({ error: "reading: write it in kana" }, 400);
        }
        this.own = [
          {
            name: given.name,
            values: {
              ja: given.ja ?? null,
              reading: given.reading ?? null,
              slot: given.slot ?? null,
            },
          },
          ...this.own.filter((one) => one.name !== given.name),
        ];
        return json(this.#detail(given.name));
      }
      case "DELETE /api/tags/overrides":
        this.own = this.own.filter((one) => one.name !== name);
        return new Response(null, { status: 204 });
      default:
        return null;
    }
  }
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
    const waiting =
      route === "GET /api/tags/suggest"
        ? this.#waits.get(searchParams.get("q") ?? "")
        : route === "GET /api/history"
          ? this.#waits.get(`history:${searchParams.get("q") ?? ""}`)
          : route === "POST /api/prompts/convert"
            ? this.#waits.get("convert")
            : route === "DELETE /api/finals/:id"
              ? this.#waits.get(`delete-final:${id}`)
              : undefined;
    if (waiting !== undefined) {
      await waiting;
    }
    const tags = this.#tags(route, searchParams, body);
    if (tags !== null) {
      return tags;
    }
    const kept = this.#kept(route, id, searchParams, body, init.signal);
    if (kept !== null) {
      return kept;
    }
    if (route === "GET /api/models-3d") {
      const charParam = searchParams.get("character_id");
      const filtered =
        charParam !== null && charParam !== ""
          ? this.models3d.filter((m) => m.character_id === Number(charParam))
          : this.models3d;
      return json({ models: structuredClone(filtered) });
    }
    const persons = this.#persons(route, id, body);
    if (persons !== null) {
      return persons;
    }
    const keeping = this.#keeping(
      route,
      pathname,
      new URL(url, "http://desk"),
      body,
    );
    if (keeping !== null) {
      return keeping;
    }
    const templating = this.#templating(route, id, body);
    if (templating !== null) {
      return templating;
    }
    const tooling = this.#tooling(route, body, new URL(url, "http://desk"));
    if (tooling !== null) {
      return tooling;
    }
    switch (route) {
      case "GET /api/info":
        return this.infoDown
          ? new Response("", { status: 502 })
          : json({
              version: "0.1.0",
              restricted_categories: false,
              llm: this.llm,
            });
      case "GET /api/models":
        return json({
          comfyui_error: null,
          inpaint: this.inpaint,
          tools: structuredClone(this.tools),
          controlnets: structuredClone(this.controlnets),
          models: [...MODELS, ...this.extraModels].map((model) =>
            (model.pictures ?? 0) > 0 && !this.editsAvailable
              ? {
                  ...model,
                  available: false,
                  missing: ["diffusion_models/edit.safetensors"],
                }
              : model,
          ),
        });
      case "GET /api/poses":
        return json({ poses: structuredClone(this.poses) });
      case "GET /api/queue":
        return this.#queue(searchParams.get("after"), init.signal);
      case "GET /api/gachas":
        return json({
          gachas: structuredClone(
            this.gachas.filter((gacha) => gacha.id < before).slice(0, limit),
          ),
        });
      case "POST /api/gachas":
        if (this.refusing !== null) {
          return json({ error: this.refusing }, 400);
        }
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
      case "GET /api/finals": {
        const kind = searchParams.get("kind");
        return json({
          finals: this.finals
            .filter(
              (final) =>
                final.id < before &&
                (kind === null || (final.kind ?? "gacha") === kind),
            )
            .slice(0, limit)
            .map((final) => this.told(final)),
        });
      }
      case "POST /api/imports": {
        const type = new Headers(init.headers).get("content-type") ?? "";
        if (!["image/png", "image/jpeg", "image/webp"].includes(type)) {
          return json({ error: "the picture is no PNG, JPEG or WebP" }, 400);
        }
        if (this.importRefusal !== null) {
          return json({ error: this.importRefusal }, 400);
        }
        const final = this.shelved("import", {
          name: searchParams.get("name") ?? "brought.png",
        });
        this.bump();
        return json(final, 201);
      }
      case "POST /api/edits": {
        const asked = body as {
          model: string;
          inputs: number[];
          prompt: string;
          width?: number;
          height?: number;
          count: number;
          magic_prompt?: boolean;
          snapback?: boolean;
        };
        this.editRequests.push({
          path: "/api/edits",
          body: structuredClone(asked),
        });
        for (const input of asked.inputs) {
          const there = this.finals.find((final) => final.id === input);
          if (there === undefined) {
            return json({ error: `no picture ${input} is on the shelf` }, 404);
          }
          if (there.state !== "done") {
            return json({ error: `picture ${input} is not drawn yet` }, 409);
          }
        }
        const model = [...MODELS, ...this.extraModels].find(
          (one) => one.id === asked.model,
        )!;
        const edit_options =
          model.family === "ideogram-4.6" &&
          (asked.magic_prompt === false || asked.snapback === false)
            ? {
                ...(asked.magic_prompt === false
                  ? { magic_prompt: false }
                  : {}),
                ...(asked.snapback === false ? { snapback: false } : {}),
              }
            : undefined;
        const recipe = {
          model: model.id,
          family: model.family,
          positive: asked.prompt,
          negative: "",
          settings: {
            ...model.recommended,
            ...(asked.width === undefined ? {} : { width: asked.width }),
            ...(asked.height === undefined ? {} : { height: asked.height }),
          },
          gacha: null,
          inputs: [...asked.inputs],
          ...(edit_options === undefined ? {} : { edit_options }),
        };
        const made = Array.from({ length: asked.count }, () =>
          this.shelved("edit", { state: "waiting", recipe }),
        );
        this.bump();
        return json(
          { id: (this.#id += 1), created: Date.now(), recipe, finals: made },
          201,
        );
      }
      case "POST /api/inpaints": {
        const asked = body as {
          picture: number;
          mask: string;
          model: string;
          positive: string;
          negative?: string;
          strength: number;
          count: number;
        };
        if (!asked.mask.startsWith("data:image/png;base64,")) {
          return json({ error: "the mask is no PNG" }, 400);
        }
        const source = this.finals.find((final) => final.id === asked.picture);
        if (source === undefined) {
          return json(
            { error: `no picture ${asked.picture} is on the shelf` },
            404,
          );
        }
        const model = MODELS.find((one) => one.id === asked.model)!;
        const recipe = {
          model: model.id,
          family: model.family,
          positive: asked.positive,
          negative: asked.negative ?? "",
          settings: { ...model.recommended },
          gacha: null,
          inputs: [asked.picture],
          strength: asked.strength,
        };
        const made = Array.from({ length: asked.count }, () =>
          this.shelved("edit", { state: "waiting", recipe }),
        );
        this.bump();
        return json(
          { id: (this.#id += 1), created: Date.now(), recipe, finals: made },
          201,
        );
      }
      case "POST /api/img2img": {
        const asked = body as {
          picture: number;
          model: string;
          positive: string;
          negative: string;
          denoise: number;
          width?: number;
          height?: number;
          count: number;
          seed?: number;
          steps?: number;
          cfg?: number;
          controlnets?: ControlNetSlot[];
          pose_id?: number;
          apply_pose_tags?: boolean;
        };
        const source = this.finals.find((final) => final.id === asked.picture);
        if (source === undefined) {
          return json(
            { error: `no picture ${asked.picture} is on the shelf` },
            404,
          );
        }
        const model = MODELS.find((one) => one.id === asked.model);
        if (model === undefined || model.family !== "sdxl") {
          return json({ error: "model: not sdxl" }, 400);
        }
        if (asked.denoise < 0.05 || asked.denoise > 1.0) {
          return json({ error: "denoise: out of range" }, 400);
        }
        const width = asked.width ?? source.width ?? model.recommended.width;
        const height =
          asked.height ?? source.height ?? model.recommended.height;
        const recipe = {
          model: model.id,
          family: model.family,
          positive: asked.positive,
          negative: asked.negative ?? "",
          settings: {
            ...model.recommended,
            width,
            height,
            ...(asked.steps === undefined ? {} : { steps: asked.steps }),
            ...(asked.cfg === undefined ? {} : { cfg: asked.cfg }),
          },
          gacha: null,
          inputs: [asked.picture],
          strength: asked.denoise,
          masked: false,
          ...(asked.controlnets !== undefined && asked.controlnets.length > 0
            ? { controlnets: asked.controlnets }
            : {}),
        };
        const made = Array.from({ length: asked.count }, () =>
          this.shelved("edit", { state: "done", recipe }),
        );
        const now = Date.now();
        this.history.unshift({
          id: (this.#id += 1),
          kind: "edit",
          inputs: [asked.picture],
          positive: asked.positive,
          negative: asked.negative ?? "",
          model: model.id,
          width,
          height,
          count: asked.count,
          seed: asked.seed ?? 1,
          uses: 1,
          first_used: now,
          last_used: now,
          gacha: null,
          picture: null,
          strength: asked.denoise,
          masked: false,
          ...(asked.controlnets !== undefined && asked.controlnets.length > 0
            ? { controlnets: asked.controlnets }
            : {}),
        });
        this.bump();
        return json(
          { id: (this.#id += 1), created: now, recipe, finals: made },
          201,
        );
      }
      case "POST /api/prompts/convert": {
        const asked = body as {
          text: string;
          to: "words" | "tags" | "instruction";
        };
        if (!this.llm) {
          return json({ error: "no LLM is set" }, 409);
        }
        if (this.converting !== null) {
          return json({ error: this.converting }, 502);
        }
        return json({
          text:
            asked.to === "words"
              ? `A picture of ${asked.text}.`
              : asked.to === "instruction"
                ? `Make <Picture 1> look like ${asked.text}.`
                : asked.text.toLowerCase().replace(/\.$/, ""),
          to: asked.to,
          elapsed: 1200,
        });
      }
      case "GET /api/finals/:id": {
        const final = this.finals.find((one) => one.id === id);
        return final === undefined
          ? json({ error: "no finished picture" }, 404)
          : json(this.told(final));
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
      case "DELETE /api/finals/:id": {
        const holders = this.characters
          .filter((one) => one.pictures.some((picture) => picture.id === id))
          .map((one) => one.name);
        const kept = [
          ...(this.album.some((one) => one.id === id)
            ? ["in the album (take it out of the album)"]
            : []),
          ...(holders.length > 0
            ? [
                `a picture of the characters ${holders.join(", ")} (take it off them)`,
              ]
            : []),
        ];
        if (kept.length > 0) {
          return json(
            {
              error: `picture ${id} cannot be deleted while it is ${kept.join("; and while it is ")}`,
            },
            409,
          );
        }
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
      }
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
      held: this.holds.length > 0,
      holds: structuredClone(this.holds),
      inbox: this.inbox.length,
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
    if (asked.steps !== undefined) {
      gacha.recipe.settings.steps = asked.steps;
    }
    if (asked.cfg !== undefined) {
      gacha.recipe.settings.cfg = asked.cfg;
    }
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
