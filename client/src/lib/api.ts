/** What the server tells of itself (`GET /api/info`). */
export interface Info {
  /** The version of image-desk that answers. */
  version: string;
  /** Whether pictures are handed on to video-desk. */
  video_desk: boolean;
  /** Whether the restricted category dictionary is offered. */
  restricted_categories: boolean;
}

/** How a picture is drawn with a model. */
export interface Settings {
  width: number;
  height: number;
  steps: number;
  cfg: number;
  sampler: string;
  scheduler: string;
}

/** A model of the catalogs (`GET /api/models`). */
export interface Model {
  id: string;
  /** `sdxl`, `anima`, `krea2` or `moss-image`. */
  family: string;
  name: string;
  /** Whether ComfyUI has every file the model cannot be drawn without. */
  available: boolean;
  /** The files it cannot do without that ComfyUI does not have, by their paths in `models/`. */
  missing: string[];
  recommended: Settings;
  /** The share of the schedule of the finished picture a quick draft runs. */
  gacha: { cut: number };
}

export interface Models {
  /** Why ComfyUI could not tell which files it has, when it could not. */
  comfyui_error: string | null;
  models: Model[];
}

/** Where a job stands: a candidate or a finished picture. */
export type JobState = "waiting" | "running" | "done" | "failed" | "cancelled";

/** What the pictures of a gacha are drawn from, as it was asked for. */
export interface Recipe {
  model: string;
  family: string;
  positive: string;
  negative: string;
  settings: Settings;
  gacha: { cut: number };
}

/** A finished picture, by its id, and where it stands. */
export interface Mark {
  id: number;
  state: JobState;
}

/** A candidate of a gacha: a quick draft of its own seed. */
export interface Candidate {
  id: number;
  seed: number;
  state: JobState;
  /** Why it failed, when it did. */
  error: string | null;
  started: number | null;
  finished: number | null;
  /** The finished picture last asked for from it, if one is there. */
  final: Mark | null;
}

/** A gacha and its candidates, in the order of their seeds. */
export interface Gacha {
  id: number;
  /** When it was asked for: Unix time in milliseconds. */
  created: number;
  recipe: Recipe;
  candidates: Candidate[];
}

/** A finished picture, drawn whole from a candidate as it was drawn. */
export interface Final {
  id: number;
  /** The gacha and the candidate it was asked from, while they are there. */
  gacha: number | null;
  candidate: number | null;
  seed: number;
  state: JobState;
  error: string | null;
  created: number;
  started: number | null;
  finished: number | null;
  recipe: Recipe;
}

/** Where the queue stands (`GET /api/queue`). */
export interface QueueStatus {
  /** Changes whenever anything of the jobs changes. */
  revision: number;
  running: { id: number; kind: "draft" | "final" } | null;
  waiting: number;
  /** Why ComfyUI could not be reached, while it cannot. */
  comfyui_error: string | null;
}

/** A gacha as it is asked for (`POST /api/gachas`). */
export interface Asked {
  model: string;
  positive: string;
  negative: string;
  width: number;
  height: number;
  count: number;
  /** The seed of the first candidate; the desk chooses one when it is left out. */
  seed?: number;
}

/** What the desk refused, with the reason it told. */
export class Refused extends Error {
  readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

async function request<T>(
  url: string,
  init: RequestInit = {},
): Promise<T | null> {
  const response = await fetch(url, init);
  if (!response.ok) {
    let told = `HTTP ${response.status}`;
    try {
      const body = (await response.json()) as { error?: unknown };
      if (typeof body.error === "string") {
        told = body.error;
      }
    } catch {
      // the body was no JSON: the status tells it
    }
    throw new Refused(response.status, told);
  }
  return response.status === 204 ? null : ((await response.json()) as T);
}

async function requestJson<T>(url: string, signal?: AbortSignal): Promise<T> {
  return (await request<T>(url, { signal })) as T;
}

function send<T>(method: string, url: string, body?: unknown): Promise<T> {
  return request<T>(url, {
    method,
    headers: body === undefined ? {} : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  }) as Promise<T>;
}

/** The query of a page of a list: before an id, and how many. */
function page(before: number | null, limit: number): string {
  const query = new URLSearchParams({ limit: String(limit) });
  if (before !== null) {
    query.set("before", String(before));
  }
  return query.toString();
}

export function fetchInfo(signal?: AbortSignal): Promise<Info> {
  return requestJson("/api/info", signal);
}

export function fetchModels(signal?: AbortSignal): Promise<Models> {
  return requestJson("/api/models", signal);
}

export async function fetchGachas(
  before: number | null,
  limit: number,
  signal?: AbortSignal,
): Promise<Gacha[]> {
  const answer = await requestJson<{ gachas: Gacha[] }>(
    `/api/gachas?${page(before, limit)}`,
    signal,
  );
  return answer.gachas;
}

export async function fetchFinals(
  before: number | null,
  limit: number,
  signal?: AbortSignal,
): Promise<Final[]> {
  const answer = await requestJson<{ finals: Final[] }>(
    `/api/finals?${page(before, limit)}`,
    signal,
  );
  return answer.finals;
}

export function fetchFinal(id: number, signal?: AbortSignal): Promise<Final> {
  return requestJson(`/api/finals/${id}`, signal);
}

/** Where the queue stands; after `revision`, once it changed or a while went by. */
export function fetchQueue(
  revision: number | null,
  signal?: AbortSignal,
): Promise<QueueStatus> {
  const after = revision === null ? "" : `?after=${revision}`;
  return requestJson(`/api/queue${after}`, signal);
}

export function askGacha(asked: Asked): Promise<Gacha> {
  return send("POST", "/api/gachas", asked);
}

export function cancelGacha(id: number): Promise<Gacha> {
  return send("POST", `/api/gachas/${id}/cancel`);
}

export async function deleteGacha(id: number): Promise<void> {
  await send("DELETE", `/api/gachas/${id}`);
}

/** Asks for the finished picture of a drawn candidate: the one asked before, while it holds. */
export function askFinal(candidate: number): Promise<Final> {
  return send("POST", "/api/finals", { candidate });
}

export function cancelFinal(id: number): Promise<Final> {
  return send("POST", `/api/finals/${id}/cancel`);
}

export async function deleteFinal(id: number): Promise<void> {
  await send("DELETE", `/api/finals/${id}`);
}

/** The draft of a candidate, a small WebP. */
export function candidatePicture(id: number): string {
  return `/api/candidates/${id}/picture`;
}

/** The finished picture, the whole PNG. */
export function finalPicture(id: number): string {
  return `/api/finals/${id}/picture`;
}

/** The finished picture as a small WebP, as a draft is. */
export function finalSmall(id: number): string {
  return `/api/finals/${id}/small`;
}
