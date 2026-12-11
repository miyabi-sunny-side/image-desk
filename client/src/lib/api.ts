/** What the server tells of itself (`GET /api/info`). */
export interface Info {
  /** The version of image-desk that answers. */
  version: string;
  /** Whether the restricted category dictionary is offered. */
  restricted_categories: boolean;
  /** Whether an LLM converts prompts between tags and words. */
  llm?: boolean;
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
  /** `sdxl`, `anima`, `krea2`, `moss-image`, `minimax-h3-image`, `p-h3-image`, `qwen-image-2.1`, or `ideogram-4.6`. */
  family: string;
  name: string;
  /** Whether ComfyUI has every file and node the model cannot be drawn without. */
  available: boolean;
  /** The files it cannot do without that ComfyUI does not have, by their paths in `models/`. */
  missing: string[];
  /** Required ComfyUI nodes (or inputs) missing for this model, when ComfyUI answered and lacks them. */
  missing_nodes?: string[];
  /** For `ideogram-4.6`, whether a Magic Prompt LoRA is installed and its node is available. */
  magic_prompt?: boolean;
  recommended: Settings;
  /** The share of the schedule of the finished picture a quick draft runs. */
  gacha: { cut: number };
  /** How many pictures an edit by it takes at most: 0 for a model that draws gachas. */
  pictures?: number;
}

export interface Models {
  /** Why ComfyUI could not tell which files it has, when it could not. */
  comfyui_error: string | null;
  models: Model[];
  /** Whether ComfyUI has the nodes an inpaint is drawn with. */
  inpaint?: boolean;
  /** The tools that do one thing with a picture of the shelf. */
  tools?: Tool[];
  /** The ControlNet models offered for SDXL pose/composition control. */
  controlnets?: ControlNetModel[];
}

/** ControlNet guidance mode (`kebab-case`). */
export type ControlNetType =
  "openpose" | "depth" | "normal" | "canny" | "lineart" | "tile" | "softedge";

/** A ControlNet model from `GET /api/models`. */
export interface ControlNetModel {
  id: string;
  family: string;
  name: string;
  kind: "union" | "single";
  types: ControlNetType[];
  available: boolean;
  missing: string[];
}

/** A ControlNet slot attached to a gacha or img2img request/recipe. */
export interface ControlNetSlot {
  controlnet: string;
  mode: ControlNetType;
  image_id: number;
  strength: number;
  start_percent: number;
  end_percent: number;
}

/** A stored ControlNet guidance image (`POST /api/control-images`). */
export interface ControlImage {
  id: number;
  width: number;
  height: number;
  url: string;
}

/** Background fill mode for BEN3 foreground extraction (`POST /api/cutouts`). */
export type CutoutBackground = "transparent" | "white" | "black" | "green";

/** Optional parameters for a tool run (`POST /api/cutouts`, `POST /api/upscales`). */
export interface ToolOptions {
  background?: CutoutBackground;
  scale?: 2 | 4;
  creativity?: number;
}

/** What a tool does with a picture of the shelf. */
export type ToolWork = "upscale" | "cutout";

/** All operations a catalog tool can perform. */
export type ToolOperation =
  ToolWork | "pose_extract" | "turnaround" | "vggt" | "mesh_3d" | "rig_3d";

/** A tool that does one thing with a picture of the shelf, without a prompt. */
export interface Tool {
  id: string;
  kind: string;
  does: ToolOperation;
  name: string;
  /** Whether ComfyUI has its files and its nodes. */
  available: boolean;
  /** The files ComfyUI lacks of it. */
  missing: string[];
  /** Whether ComfyUI has its nodes. */
  nodes: boolean;
}

/** Where a job stands: a candidate or a finished picture. */
export type JobState = "waiting" | "running" | "done" | "failed" | "cancelled";

/** Optional family-specific parameters for an edit order or template (Ideogram 4.6). */
export interface EditOptions {
  magic_prompt?: boolean;
  snapback?: boolean;
}

/** What the pictures of a gacha are drawn from, as it was asked for. */
export interface Recipe {
  /** The id of the model, or of the tool. */
  model: string;
  /** The family of the model: a tool has none. */
  family: string | null;
  positive: string;
  negative: string;
  settings: Settings;
  /** How a draft is drawn: an edit draws none. */
  gacha: { cut: number } | null;
  /** The finished pictures an edit is made from, the first the one it edits. */
  inputs?: number[];
  /** How strongly an inpaint or img2img redraws its input. */
  strength?: number;
  /** Whether a strength-based edit uses a mask (`true` = inpaint, `false` = img2img). */
  masked?: boolean;
  /** What a tool did to its one input: the work of a tool has no prompt, and of the settings
   * its size alone. */
  tool?: ToolWork;
  /** Custom parameters applied to a tool run, when non-default values were chosen. */
  tool_options?: ToolOptions;
  /** Custom family-specific parameters applied to an edit run, when non-default values were chosen. */
  edit_options?: EditOptions;
  /** ControlNet slots applied to SDXL gacha / final / img2img orders. */
  controlnets?: ControlNetSlot[];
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

/** What a finished picture of the shelf is: drawn from a gacha, made by an edit, or brought. */
export type FinalKind = "gacha" | "edit" | "import";

/** A finished picture of the shelf: drawn whole from a candidate, made by an edit, or brought. */
export interface Final {
  id: number;
  kind?: FinalKind;
  width?: number;
  height?: number;
  /** The name of a picture brought. */
  name?: string | null;
  /** The gacha and the candidate it was asked from, while they are there. */
  gacha: number | null;
  candidate: number | null;
  seed: number;
  state: JobState;
  error: string | null;
  created: number;
  started: number | null;
  finished: number | null;
  /** How it was drawn: a picture brought has none. */
  recipe: Recipe | null;
  /** Whether it is in the album, since when (milliseconds; null when it is not) and the
   * labels it bears, by their names. */
  album?: boolean;
  added?: number | null;
  labels?: { id: number; name: string }[];
  /** Where it is fetched whole and small. */
  picture?: string;
  small?: string;
}

/** Where the queue stands (`GET /api/queue`). */
export interface QueueStatus {
  /** Changes whenever anything of the jobs changes. */
  revision: number;
  running: { id: number; kind: "draft" | "final" } | null;
  waiting: number;
  /** Why ComfyUI could not be reached, while it cannot. */
  comfyui_error: string | null;
  /** How many pictures wait in the inbox. */
  inbox?: number;
  /** Whether anyone holds the queue, and who, why and until when. */
  held?: boolean;
  holds?: Hold[];
}

/** Someone holding the queue: no job is begun while anyone does. */
export interface Hold {
  by: string;
  reason: string;
  since_unix: number;
  /** When it runs out, null for one until it is lifted. */
  until_unix: number | null;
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
  /** Optional ControlNet guidance slots (SDXL only, up to 4). */
  controlnets?: ControlNetSlot[];
  /** Optional linked 3D pose id for SDXL auxiliary tag auto-attachment. */
  pose_id?: number;
  /** Whether to append the linked pose's auxiliary tags (default true). */
  apply_pose_tags?: boolean;
  /** Optional sampling step count override (`1..=150`). */
  steps?: number;
  /** Optional classifier-free guidance override (`1.0..=30.0`). */
  cfg?: number;
}

/** What the desk refused, with the reason it told. */
export class Refused extends Error {
  readonly status: number;
  readonly needsKey: boolean;

  constructor(status: number, message: string, needsKey = false) {
    super(message);
    this.status = status;
    this.needsKey = needsKey;
  }
}

async function request<T>(
  url: string,
  init: RequestInit = {},
): Promise<T | null> {
  const response = await fetch(url, init);
  if (!response.ok) {
    let told = `HTTP ${response.status}`;
    let needsKey = false;
    try {
      const body = (await response.json()) as {
        error?: unknown;
        needs_key?: unknown;
      };
      if (typeof body.error === "string") {
        told = body.error;
      }
      if (body.needs_key === true) {
        needsKey = true;
      }
    } catch {
      // the body was no JSON: the status tells it
    }
    throw new Refused(response.status, told, needsKey);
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
  kind: FinalKind | null = null,
): Promise<Final[]> {
  const answer = await requestJson<{ finals: Final[] }>(
    `/api/finals?${page(before, limit)}${kind === null ? "" : `&kind=${kind}`}`,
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

/** Where a fetch of the tag dictionary stands (`fetch` of `GET /api/tags/dictionary`). */
export interface TagProgress {
  state: "idle" | "running" | "done" | "failed" | "stopped";
  stage: "fetching" | "unpacking" | "reading" | "writing" | "installing" | null;
  /** The source being fetched. */
  source: string | null;
  done: number;
  total: number;
  error: string | null;
  started: number | null;
  finished: number | null;
}

/** A source of the tag dictionary, where it comes from and under what license. */
export interface TagSource {
  name: string;
  url: string;
  sha256: string;
  size: number;
  license: string;
  home: string | null;
}

/** Where the tag dictionary stands (`GET /api/tags/dictionary`). */
export interface TagStatus {
  /** The dictionary in use: its version, when it was made, and how many tags are shown. */
  installed: { version: string; built: number; tags: number } | null;
  /** The version this build pins. */
  latest: string;
  /** Whether the dictionary in use is the one pinned. */
  current: boolean;
  restricted_categories: boolean;
  sources: TagSource[];
  fetch: TagProgress;
}

/** A tag, with the user's overrides over the dictionary. */
export interface Tag {
  kind: "tag";
  name: string;
  type: string;
  category: string;
  slot: string;
  posts: number;
  ja: string | null;
  reading: string | null;
  overridden: boolean;
}

/** A tag a search found, and what of it was found. */
export interface Suggestion extends Tag {
  matched: "name" | "alias" | "ja" | "reading";
}

/** The Japanese name, reading and slot of a tag, each where it is given. */
export interface TagValues {
  ja: string | null;
  reading: string | null;
  slot: string | null;
}

/** A tag with all that is known of it (`GET /api/tags/entry`). */
export interface TagDetail extends Tag {
  aliases: string[];
  ja_more: string[];
  /** What the dictionary says, for a tag it has. */
  dictionary: TagValues | null;
  /** What the user said. */
  override: TagValues | null;
}

/** A category of the tags, its slots and how many tags they hold. */
export interface TagCategory {
  id: string;
  count: number;
  slots: { id: string; count: number }[];
}

export function fetchTagStatus(signal?: AbortSignal): Promise<TagStatus> {
  return requestJson("/api/tags/dictionary", signal);
}

export function startTagFetch(): Promise<TagStatus> {
  return send("POST", "/api/tags/dictionary/fetch");
}

export function cancelTagFetch(): Promise<TagStatus> {
  return send("POST", "/api/tags/dictionary/cancel");
}

export async function deleteTagDictionary(): Promise<void> {
  await send("DELETE", "/api/tags/dictionary");
}

export async function suggestTags(
  typed: string,
  signal?: AbortSignal,
): Promise<Suggestion[]> {
  const query = new URLSearchParams({ q: typed, limit: "10" });
  const answer = await requestJson<{ suggestions: Suggestion[] }>(
    `/api/tags/suggest?${query}`,
    signal,
  );
  return answer.suggestions;
}

export function fetchTagEntry(name: string): Promise<TagDetail> {
  return requestJson(`/api/tags/entry?${new URLSearchParams({ name })}`);
}

export async function fetchTagCategories(): Promise<TagCategory[]> {
  const answer = await requestJson<{ categories: TagCategory[] }>(
    "/api/tags/categories",
  );
  return answer.categories;
}

export async function fetchOverrides(): Promise<TagDetail[]> {
  const answer = await requestJson<{ overrides: TagDetail[] }>(
    "/api/tags/overrides",
  );
  return answer.overrides;
}

/** Keeps the user's values of tag `name`: what is left out is the dictionary's. */
export function putOverride(
  name: string,
  values: Partial<TagValues>,
): Promise<TagDetail> {
  return send("PUT", "/api/tags/overrides", { name, ...values });
}

export async function deleteOverride(name: string): Promise<void> {
  await send("DELETE", `/api/tags/overrides?${new URLSearchParams({ name })}`);
}

/** A tag a completion found, and what is written when it is chosen. */
export interface TagCompletion extends Tag {
  matched: "name" | "alias" | "ja" | "reading";
  insert: string;
}

/** A prompt set a completion found: its prompt is written when it is chosen. */
export interface SetCompletion {
  kind: "set";
  id: number;
  label: string;
  reading: string | null;
  matched: "label" | "reading";
  insert: string;
}

/** A LoRA of the family of the model a completion was asked for: its item and trained words
 * are written when it is chosen. */
export interface LoraCompletion {
  kind: "lora";
  id: number;
  name: string;
  title: string;
  strength: number;
  insert: string;
}

/** A character a completion found: what is known of it is written when it is chosen. */
export interface CharacterCompletion {
  kind: "character";
  id: number;
  name: string;
  reading: string | null;
  matched: "name" | "reading";
  insert: string;
}

export type Completion =
  TagCompletion | SetCompletion | LoraCompletion | CharacterCompletion;

/** The candidates for what is typed in a prompt: tags, prompt sets, characters, and with
 * `model` the LoRAs of its family. */
export async function completions(
  typed: string,
  signal?: AbortSignal,
  model?: string | null,
): Promise<Completion[]> {
  const query = new URLSearchParams({ q: typed, limit: "8" });
  if (model !== undefined && model !== null) {
    query.set("model", model);
  }
  const answer = await requestJson<{ suggestions: Completion[] }>(
    `/api/tags/suggest?${query}`,
    signal,
  );
  return answer.suggestions;
}

/** Why a LoRA an item names cannot be drawn with. */
export type LoraProblem =
  "missing" | "not_ready" | "undecided" | "other_family" | "strength";

/** An item of a prompt as the server reads it. */
export interface PromptItem {
  kind: "tag" | "text" | "lora";
  /** The strength a LoRA is drawn at, and why it cannot be, for a LoRA. */
  strength?: number;
  problem?: LoraProblem;
  /** What was written. */
  text: string;
  /** The tag's name and type, for a tag. */
  name?: string;
  type?: string;
  /** As it comes, unrounded (1.2100000000000002). */
  weight: number;
  break: boolean;
}

/** A prompt as it is read and sent. */
export interface ReadPrompt {
  items: PromptItem[];
  sent: string;
  weights_left_out: boolean;
}

/** How the prompts are read and what the model is sent (`POST /api/prompts/preview`). */
export interface Preview {
  model: string;
  family: string;
  /** Whether the family reads weights. */
  weights: boolean;
  positive: ReadPrompt;
  negative: ReadPrompt;
}

export async function previewPrompts(
  asked: {
    model: string;
    positive: string;
    negative: string;
    pose_id?: number;
    apply_pose_tags?: boolean;
  },
  signal?: AbortSignal,
): Promise<Preview> {
  return (await request<Preview>("/api/prompts/preview", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(asked),
    signal,
  })) as Preview;
}

/** A tag of a list, with what a prompt is written with for it. */
export interface ListedTag extends Tag {
  insert: string;
}

/** The tags of a slot or a category (`of`), those `typed` narrows them to, the most used first,
 * from `offset` on, and how many there are in all. */
export async function listTags(
  of: { slot: string } | { category: string },
  typed: string,
  offset: number,
  signal?: AbortSignal,
): Promise<{ tags: ListedTag[]; total: number }> {
  const query = new URLSearchParams({
    ...of,
    offset: String(offset),
    limit: String(LISTED),
  });
  if (typed.trim() !== "") {
    query.set("q", typed);
  }
  return requestJson(`/api/tags?${query}`, signal);
}

/** How many tags a list reads at a time. */
export const LISTED = 50;

/** The tags of the whole dictionary `typed` finds, the best first. */
export async function findTags(
  typed: string,
  signal?: AbortSignal,
): Promise<TagCompletion[]> {
  const query = new URLSearchParams({ q: typed, limit: String(LISTED) });
  const answer = await requestJson<{ suggestions: Completion[] }>(
    `/api/tags/suggest?${query}`,
    signal,
  );
  return answer.suggestions.filter(
    (one): one is TagCompletion => one.kind === "tag",
  );
}

export type SetCategory =
  "character" | "composition" | "pose" | "style" | "other";

/** A prompt set: a prompt kept under a label, to put in by it. */
export interface PromptSet {
  id: number;
  label: string;
  reading: string | null;
  body: string;
  category: SetCategory;
  created: number;
  updated: number;
}

/** What a prompt set is kept with. */
export interface SetGiven {
  label: string;
  reading?: string;
  body: string;
  category?: SetCategory;
}

/** Result of importing built-in presets (`POST /api/sets/seed`). */
export interface SeededSets {
  added: number;
  skipped: number;
}

export async function fetchSets(category?: SetCategory): Promise<PromptSet[]> {
  const query = category === undefined ? "" : `?category=${category}`;
  const answer = await requestJson<{ sets: PromptSet[] }>(`/api/sets${query}`);
  return answer.sets;
}

/** Keeps a new prompt set; a label another set has is refused (409). */
export function createSet(given: SetGiven): Promise<PromptSet> {
  return send("POST", "/api/sets", given);
}

export function updateSet(id: number, given: SetGiven): Promise<PromptSet> {
  return send("PUT", `/api/sets/${id}`, given);
}

export async function deleteSet(id: number): Promise<void> {
  await send("DELETE", `/api/sets/${id}`);
}

export function seedSets(): Promise<SeededSets> {
  return send("POST", "/api/sets/seed");
}

/** A prompt asked for before, with what it was drawn with last. */
export interface HistoryEntry {
  id: number;
  kind?: "gacha" | "edit";
  /** The pictures an edit was made from last, in their order. */
  inputs?: number[];
  positive: string;
  negative: string;
  model: string;
  width: number;
  height: number;
  count: number;
  seed: number;
  uses: number;
  first_used: number;
  last_used: number;
  gacha: number | null;
  picture: { kind: string; id: number; url: string } | null;
  /** Denoise / inpaint strength when linked to a strength-based SDXL order. */
  strength?: number;
  /** Whether a strength-based order used an inpaint mask (`false` = img2img). */
  masked?: boolean;
  /** ControlNet slots used by the linked order, while it is still present. */
  controlnets?: ControlNetSlot[];
}

/** How many entries of the history a search reads at a time. */
export const HISTORY_READ = 30;

/** The entries of the history holding every word of `typed`, the last used first, from
 * `offset` on. */
export async function fetchHistory(
  typed: string,
  offset: number,
  signal?: AbortSignal,
  kind: "gacha" | "edit" | null = null,
): Promise<HistoryEntry[]> {
  const query = new URLSearchParams({
    offset: String(offset),
    limit: String(HISTORY_READ),
  });
  if (kind !== null) {
    query.set("kind", kind);
  }
  if (typed.trim() !== "") {
    query.set("q", typed);
  }
  const answer = await requestJson<{ history: HistoryEntry[] }>(
    `/api/history?${query}`,
    signal,
  );
  return answer.history;
}

export async function deleteHistory(id: number): Promise<void> {
  await send("DELETE", `/api/history/${id}`);
}

/** Where the fetch of a LoRA is. */
export type LoraState = "waiting" | "fetching" | "ready" | "failed" | "stopped";

/** A LoRA installed from Civitai or Civitai.red. */
export interface Lora {
  id: number;
  name: string;
  title: string;
  version: string;
  site: string;
  model_id: number;
  version_id: number;
  base_model: string;
  /** Null while it is undecided. */
  family: string | null;
  trained_words: string[];
  strength: number;
  size: number;
  state: LoraState;
  error: string | null;
  progress: { done: number; total: number } | null;
  preview: { url: string; level: number } | null;
  created: number;
  updated: number;
  /** What a prompt is written with when it is chosen. */
  insert: string;
}

export function fetchLoras(
  signal?: AbortSignal,
): Promise<{ installs: boolean; loras: Lora[] }> {
  return requestJson("/api/loras", signal);
}

/** Installs the LoRA of `source` (an address or a number of a model of Civitai). */
export function addLora(asked: {
  source: string;
  version?: number;
  name?: string;
}): Promise<Lora> {
  return send("POST", "/api/loras", asked);
}

/** A version of a LoRA returned by Civitai search. */
export interface LoraSearchVersion {
  version_id: number;
  name: string;
  base_model: string;
  family: string | null;
  trained_words: string[];
  size: number;
  preview: string | null;
  installed_state: LoraState | null;
}

/** A LoRA model returned by Civitai search. */
export interface LoraSearchModel {
  model_id: number;
  site: string;
  name: string;
  creator: string;
  downloads: number;
  versions: LoraSearchVersion[];
}

/** Result of `GET /api/loras/search`. */
export interface LoraSearchResult {
  items: LoraSearchModel[];
  next_cursor: string | null;
  has_key: boolean;
}

/** Parameters for searching LoRAs on Civitai / Civitai.red. */
export interface LoraSearchParams {
  site?: string;
  q?: string;
  base_model?: string;
  sort?: string;
  cursor?: string;
  limit?: number;
}

/** Searches LoRAs via the desk proxy (`GET /api/loras/search`). */
export function searchLoras(
  params: LoraSearchParams,
  signal?: AbortSignal,
): Promise<LoraSearchResult> {
  const query = new URLSearchParams();
  if (params.site !== undefined && params.site !== "") {
    query.set("site", params.site);
  }
  if (params.q !== undefined && params.q.trim() !== "") {
    query.set("q", params.q.trim());
  }
  if (params.base_model !== undefined && params.base_model !== "") {
    query.set("base_model", params.base_model);
  }
  if (params.sort !== undefined && params.sort !== "") {
    query.set("sort", params.sort);
  }
  if (params.cursor !== undefined && params.cursor !== "") {
    query.set("cursor", params.cursor);
  }
  if (params.limit !== undefined) {
    query.set("limit", String(params.limit));
  }
  const qs = query.toString();
  return requestJson(`/api/loras/search${qs === "" ? "" : `?${qs}`}`, signal);
}

export function changeLora(
  id: number,
  changed: {
    name?: string;
    strength?: number;
    trained_words?: string[];
    family?: string | null;
  },
): Promise<Lora> {
  return send("PATCH", `/api/loras/${id}`, changed);
}

export async function deleteLora(id: number): Promise<void> {
  await send("DELETE", `/api/loras/${id}`);
}

export function cancelLora(id: number): Promise<Lora> {
  return send("POST", `/api/loras/${id}/cancel`, {});
}

export function refetchLora(id: number): Promise<Lora> {
  return send("POST", `/api/loras/${id}/fetch`, {});
}

/** Whether the key of Civitai is kept; the key itself is never told. */
export function fetchCivitai(): Promise<{ key: boolean }> {
  return requestJson("/api/civitai");
}

export async function putCivitaiKey(key: string): Promise<void> {
  await send("PUT", "/api/civitai/key", { key });
}

export async function deleteCivitaiKey(): Promise<void> {
  await send("DELETE", "/api/civitai/key");
}

/** Keeps a picture brought (PNG, JPEG or WebP) on the shelf. */
export function importPicture(file: Blob, name: string): Promise<Final> {
  return request<Final>(`/api/imports?${new URLSearchParams({ name })}`, {
    method: "POST",
    headers: { "content-type": file.type || "application/octet-stream" },
    body: file,
  }) as Promise<Final>;
}

/** An edit as it is asked for (`POST /api/edits`). */
export interface EditAsked {
  model: string;
  /** Ids of the shelf, in the order the prompt counts them. */
  inputs: number[];
  prompt: string;
  width?: number;
  height?: number;
  count: number;
  seed?: number;
  magic_prompt?: boolean;
  snapback?: boolean;
}

/** An edit: the finished pictures a model makes from pictures of the shelf. */
export interface Edit {
  id: number;
  created: number;
  recipe: Recipe;
  finals: Final[];
}

export function askEdit(asked: EditAsked): Promise<Edit> {
  return send("POST", "/api/edits", asked);
}

/** Has several models each make the same edit, to be laid side by side. */
export async function askEdits(
  asked: Omit<EditAsked, "model"> & { models: string[] },
): Promise<Edit[]> {
  const answer = await send<{ edits: Edit[] }>(
    "POST",
    "/api/edits/many",
    asked,
  );
  return answer.edits;
}

/** A prompt converted between tags and words by the LLM of the server. */
export function convertPrompt(
  text: string,
  to: "words" | "tags" | "instruction",
): Promise<{ text: string; to: string; elapsed: number }> {
  return send("POST", "/api/prompts/convert", { text, to });
}

/** An inpaint as it is asked for (`POST /api/inpaints`): the picture of the shelf, the mask
 * (a PNG of its size, white where it is drawn again) and how. */
export interface InpaintAsked {
  picture: number;
  mask: string;
  model: string;
  positive: string;
  negative?: string;
  strength: number;
  count: number;
  seed?: number;
}

export function askInpaint(asked: InpaintAsked): Promise<Edit> {
  return send("POST", "/api/inpaints", asked);
}

/** An SDXL image-to-image order (`POST /api/img2img`). */
export interface Img2ImgAsked {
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
  sampler?: string;
  scheduler?: string;
  controlnets?: ControlNetSlot[];
  pose_id?: number;
  apply_pose_tags?: boolean;
}

/** Redraws a finished picture with an SDXL model at `denoise` (`POST /api/img2img`). */
export function askImg2Img(asked: Img2ImgAsked): Promise<Edit> {
  return send("POST", "/api/img2img", asked);
}

/** Uploads a ControlNet guidance image (`POST /api/control-images`). */
export async function uploadControlImage(file: Blob): Promise<ControlImage> {
  const type =
    file.type && file.type.startsWith("image/") ? file.type : "image/png";
  return (await request<ControlImage>("/api/control-images", {
    method: "POST",
    headers: { "content-type": type },
    body: file,
  })) as ControlImage;
}

/** URL of a stored ControlNet guidance image. */
export function controlImageUrl(id: number): string {
  return `/api/control-images/${id}`;
}

/** Deletes an unreferenced ControlNet guidance image (`DELETE /api/control-images/{id}`). */
export async function deleteControlImage(id: number): Promise<void> {
  await request<null>(`/api/control-images/${id}`, { method: "DELETE" });
}

/** A saved 3D pose (or externally imported ControlNet pose map set). */
export interface Pose {
  id: number;
  name: string;
  reading: string;
  pose_json: unknown | null;
  tags: string;
  openpose_image: number | null;
  depth_image: number | null;
  normal_image: number | null;
  preview_image: number | null;
  created: number;
  updated: number;
}

export interface CreatePose {
  name: string;
  reading?: string;
  pose_json?: unknown | null;
  tags?: string;
  openpose_image?: number | null;
  depth_image?: number | null;
  normal_image?: number | null;
  preview_image?: number | null;
}

export interface UpdatePose {
  name?: string;
  reading?: string;
  pose_json?: unknown | null;
  tags?: string;
  openpose_image?: number | null;
  depth_image?: number | null;
  normal_image?: number | null;
  preview_image?: number | null;
}

export async function fetchPoses(
  query = "",
  signal?: AbortSignal,
): Promise<Pose[]> {
  const qs =
    query.trim() === "" ? "" : `?q=${encodeURIComponent(query.trim())}`;
  const res = await requestJson<{ poses: Pose[] }>(`/api/poses${qs}`, signal);
  return res.poses;
}

export function fetchPose(id: number, signal?: AbortSignal): Promise<Pose> {
  return requestJson<Pose>(`/api/poses/${id}`, signal);
}

export function createPose(input: CreatePose): Promise<Pose> {
  return send("POST", "/api/poses", input);
}

export function updatePose(id: number, patch: UpdatePose): Promise<Pose> {
  return send("PATCH", `/api/poses/${id}`, patch);
}

export async function deletePose(id: number): Promise<void> {
  await send("DELETE", `/api/poses/${id}`);
}

export async function importPoseFiles(
  files: FileList | File[],
  name?: string,
  tags?: string,
): Promise<Pose> {
  const form = new FormData();
  if (name !== undefined && name.trim() !== "") {
    form.append("name", name.trim());
  }
  if (tags !== undefined && tags.trim() !== "") {
    form.append("tags", tags.trim());
  }
  for (const file of Array.from(files)) {
    form.append("file", file, file.name);
  }
  return (await request<Pose>("/api/poses/import", {
    method: "POST",
    body: form,
  })) as Pose;
}

/** A picture a character holds: on the shelf, with its role. */
export interface CharacterPicture {
  id: number;
  /** What it shows of them (the front, the whole body, a face), or "". */
  role: string;
  width: number;
  height: number;
  picture: string;
  small: string;
}

/** A character: what draws one person, and the pictures that show them, in their order. */
export interface Character {
  id: number;
  name: string;
  reading: string | null;
  memo: string;
  /** The prompt of tags that draws them, which may name LoRAs. */
  tags: string;
  /** What they look like, in words. */
  description: string;
  created: number;
  updated: number;
  pictures: CharacterPicture[];
}

/** What a character is kept with. */
export interface CharacterGiven {
  name?: string;
  reading?: string;
  memo?: string;
  tags?: string;
  description?: string;
  pictures?: { id: number; role?: string }[];
}

export async function fetchCharacters(): Promise<Character[]> {
  const answer = await requestJson<{ characters: Character[] }>(
    "/api/characters",
  );
  return answer.characters;
}

export function fetchCharacter(id: number): Promise<Character> {
  return requestJson(`/api/characters/${id}`);
}

/** Keeps a new character; a name another has is refused (409). */
export function createCharacter(given: CharacterGiven): Promise<Character> {
  return send("POST", "/api/characters", given);
}

/** Changes what is given; `pictures` given take the place of all it held. */
export function changeCharacter(
  id: number,
  given: CharacterGiven,
): Promise<Character> {
  return send("PATCH", `/api/characters/${id}`, given);
}

export async function deleteCharacter(id: number): Promise<void> {
  await send("DELETE", `/api/characters/${id}`);
}

/** Has a tool do `work` with finished picture `picture`: one finished picture is made of it,
 * as an edit is. */
export function askTool(
  work: ToolWork,
  picture: number,
  tool?: string,
  options?: ToolOptions,
): Promise<Edit> {
  return send("POST", work === "upscale" ? "/api/upscales" : "/api/cutouts", {
    picture,
    ...(tool === undefined ? {} : { tool }),
    ...(options?.background === undefined
      ? {}
      : { background: options.background }),
    ...(options?.scale === undefined ? {} : { scale: options.scale }),
    ...(options?.creativity === undefined
      ? {}
      : { creativity: options.creativity }),
  });
}

/** Where the hold of the queue stands. */
export interface Standing {
  held: boolean;
  holds: Hold[];
  making: number;
  queued: number;
  idle: boolean;
}

/** Holds the queue as `by`, for `minutes` (null until it is lifted). */
export function holdQueue(
  by: string,
  reason: string,
  minutes: number | null,
): Promise<Standing> {
  return send("PUT", "/api/hold", { by, reason, minutes });
}

/** Lifts the hold of `by`. */
export function releaseQueue(by: string): Promise<Standing> {
  return send("DELETE", `/api/hold?by=${encodeURIComponent(by)}`);
}

/** A template: an edit kept under a name, applied to any picture of the shelf as its first:
 * of a model with its instruction and references, or of a tool. */
export interface Template {
  id: number;
  name: string;
  reading: string | null;
  /** The model that edits, for a template of a model. */
  model: string | null;
  /** Its instruction: empty for a tool. */
  prompt: string;
  /** The pictures of the shelf it takes after the one it is applied to. */
  references: number[];
  /** How many pictures it makes, applied alone: a step of a flow makes one. */
  count: number;
  /** What a template of a tool does, and by which tool (the first that can, when none). */
  tool: ToolWork | null;
  tool_id: string | null;
  /** Non-default Ideogram 4.6 options saved with the template, if any. */
  edit_options?: EditOptions;
  created: number;
  updated: number;
}

/** A template as it is kept. */
export type TemplateGiven =
  | {
      name: string;
      reading?: string;
      model: string;
      prompt: string;
      references?: number[];
      count?: number;
      magic_prompt?: boolean;
      snapback?: boolean;
    }
  | { name: string; reading?: string; tool: ToolWork; tool_id?: string };

/** A flow: templates in their order, under a name. */
export interface Flow {
  id: number;
  name: string;
  reading: string | null;
  steps: { template: number; name: string }[];
  created: number;
  updated: number;
}

/** Where a step of a run stands: `pending` while the run waits on the step before, `skipped`
 * when the run stopped before it and it was never asked for. */
export type StepState = "pending" | "skipped" | JobState;

/** A run of a flow from a picture of the shelf. */
export interface Run {
  id: number;
  flow: number | null;
  name: string;
  picture: number;
  /** Whether the picture it began from was deleted from the shelf since. */
  picture_deleted: boolean;
  state: "running" | "done" | "failed" | "cancelled";
  /** Why it failed, naming the step. */
  error: string | null;
  steps: {
    template: number;
    name: string;
    does: "edit" | ToolWork;
    model: string;
    edit: number | null;
    picture: number | null;
    /** Whether the picture it handed on was deleted from the shelf since. */
    picture_deleted: boolean;
    state: StepState;
  }[];
  created: number;
  updated: number;
}

export async function fetchTemplates(): Promise<Template[]> {
  return (await requestJson<{ templates: Template[] }>("/api/templates"))
    .templates;
}

export function createTemplate(given: TemplateGiven): Promise<Template> {
  return send("POST", "/api/templates", given);
}

export function changeTemplate(
  id: number,
  given: TemplateGiven,
): Promise<Template> {
  return send("PUT", `/api/templates/${id}`, given);
}

export async function deleteTemplate(id: number): Promise<void> {
  await send("DELETE", `/api/templates/${id}`);
}

/** Has template `id` edit picture `picture` of the shelf, as its first. */
export function applyTemplate(id: number, picture: number): Promise<Edit> {
  return send("POST", `/api/templates/${id}/apply`, { picture });
}

export async function fetchFlows(): Promise<Flow[]> {
  return (await requestJson<{ flows: Flow[] }>("/api/flows")).flows;
}

export function createFlow(given: {
  name: string;
  reading?: string;
  steps: number[];
}): Promise<Flow> {
  return send("POST", "/api/flows", given);
}

export function changeFlow(
  id: number,
  given: { name: string; reading?: string; steps: number[] },
): Promise<Flow> {
  return send("PUT", `/api/flows/${id}`, given);
}

export async function deleteFlow(id: number): Promise<void> {
  await send("DELETE", `/api/flows/${id}`);
}

/** Runs flow `id` from picture `picture` of the shelf. */
export function runFlow(id: number, picture: number): Promise<Run> {
  return send("POST", `/api/flows/${id}/runs`, { picture });
}

export async function fetchRuns(limit = 20): Promise<Run[]> {
  return (await requestJson<{ runs: Run[] }>(`/api/runs?limit=${limit}`)).runs;
}

/** Stops a run at the step it is at. */
export function cancelRun(id: number): Promise<Run> {
  return send("POST", `/api/runs/${id}/cancel`);
}

/** Lets the record of run `id`, which ended, go: the pictures it made stay on the shelf. */
export async function forgetRun(id: number): Promise<void> {
  await send("DELETE", `/api/runs/${id}`);
}

/** A label of the album, with how many pictures bear it. */
export interface Label {
  id: number;
  name: string;
  reading: string | null;
  count: number;
  created: number;
  updated: number;
}

/** A picture of the album: a finished picture, which tells its album and labels itself. */
export type AlbumEntry = Final;

/** The labels, and how many pictures the album holds. */
export async function fetchLabels(): Promise<{
  labels: Label[];
  album: number;
}> {
  return requestJson("/api/labels");
}

/** Names a label: 409 when another label has the name. */
export function createLabel(name: string, reading?: string): Promise<Label> {
  return send("POST", "/api/labels", {
    name,
    ...(reading === undefined ? {} : { reading }),
  });
}

export function renameLabel(
  id: number,
  name: string,
  reading?: string,
): Promise<Label> {
  return send("PUT", `/api/labels/${id}`, {
    name,
    ...(reading === undefined ? {} : { reading }),
  });
}

export async function deleteLabel(id: number): Promise<void> {
  await send("DELETE", `/api/labels/${id}`);
}

/** A page of the album: of every label of `labels`, of one `kind` when told. */
export function fetchAlbum(
  labels: readonly number[],
  offset: number,
  limit: number,
  kind?: FinalKind | null,
): Promise<{
  pictures: AlbumEntry[];
  total: number;
  offset: number;
  limit: number;
}> {
  const query = new URLSearchParams({
    offset: String(offset),
    limit: String(limit),
  });
  if (labels.length > 0) {
    query.set("labels", labels.join(","));
  }
  if (kind !== undefined && kind !== null) {
    query.set("kind", kind);
  }
  return requestJson(`/api/album?${query.toString()}`);
}

/** Puts a finished picture in the album. */
export function putInAlbum(id: number): Promise<AlbumEntry> {
  return send("PUT", `/api/album/${id}`);
}

/** Takes a picture out of the album, with its labels. */
export async function takeOutOfAlbum(id: number): Promise<void> {
  await send("DELETE", `/api/album/${id}`);
}

/** Puts label `label` on picture `id`, and the picture in the album: answers the picture. */
export function putLabel(id: number, label: number): Promise<Final> {
  return send("PUT", `/api/album/${id}/labels/${label}`);
}

/** Takes label `label` off picture `id`: answers the picture. */
export function takeLabel(id: number, label: number): Promise<Final> {
  return send("DELETE", `/api/album/${id}/labels/${label}`);
}

/** A picture another tool handed in: who sent it, what they ask, where it came from. */
export interface InboxItem {
  id: number;
  sender: string;
  note: string;
  source: string | null;
  name: string | null;
  width: number;
  height: number;
  received: number;
  picture: string;
  small: string;
}

export async function fetchInbox(): Promise<InboxItem[]> {
  return (
    await requestJson<{ count: number; items: InboxItem[] }>("/api/inbox")
  ).items;
}

/** Takes a picture of the inbox onto the shelf, into the album too when asked. */
export function takeFromInbox(
  id: number,
  into: { album?: boolean; labels?: number[] },
): Promise<Final> {
  return send("POST", `/api/inbox/${id}/take`, into);
}

/** Throws a picture of the inbox away. */
export async function throwAway(id: number): Promise<void> {
  await send("DELETE", `/api/inbox/${id}`);
}

/** An asynchronous SAM 3D Body pose extraction job. */
export interface PoseExtraction {
  id: number;
  source_picture: number;
  name: string;
  state: JobState;
  pose_id: number | null;
  error: string | null;
  created: number;
  updated: number;
}

/** Queues SAM 3D Body 3D pose extraction from shelf picture `picture`. */
export function extractPoseFromPicture(
  picture: number,
  name?: string,
): Promise<PoseExtraction> {
  return send("POST", "/api/poses/extract", {
    picture,
    ...(name !== undefined && name.trim() !== "" ? { name: name.trim() } : {}),
  });
}

/** Fetches the status of pose extraction job `id`. */
export function fetchPoseExtraction(id: number): Promise<PoseExtraction> {
  return requestJson(`/api/poses/extract/${id}`);
}

/** A 360-degree turnaround job and its serial VGGT geometry estimation state. */
export interface Turnaround {
  id: number;
  source_picture: number;
  state: JobState;
  video_file: string | null;
  frames: string[];
  frame_count: number;
  cutout: boolean;
  run_vggt: boolean;
  seed?: number | null;
  vggt_state: "idle" | JobState;
  vggt_cameras_file: string | null;
  vggt_pointcloud_file: string | null;
  error: string | null;
  created: number;
  updated: number;
}

/** Lists all 360-degree turnarounds, newest first. */
export async function fetchTurnarounds(): Promise<Turnaround[]> {
  return (
    (await requestJson<{ turnarounds?: Turnaround[] }>("/api/turnarounds"))
      .turnarounds ?? []
  );
}

/** Fetches turnaround `id`. */
export function fetchTurnaround(id: number): Promise<Turnaround> {
  return requestJson(`/api/turnarounds/${id}`);
}

/** Starts a 360-degree turnaround job (MiniMini-H3 + optional VGGT). */
export function createTurnaround(body: {
  picture: number;
  frame_count?: number;
  cutout?: boolean;
  run_vggt?: boolean;
  seed?: number;
}): Promise<Turnaround> {
  return send("POST", "/api/turnarounds", body);
}

/** Cancels a running or waiting turnaround. */
export function cancelTurnaround(id: number): Promise<Turnaround> {
  return send("POST", `/api/turnarounds/${id}/cancel`);
}

/** Deletes a turnaround and its files. */
export async function deleteTurnaround(id: number): Promise<void> {
  await send("DELETE", `/api/turnarounds/${id}`);
}

/** Runs or re-runs VGGT geometry estimation for turnaround `id`. */
export function runTurnaroundVggt(id: number): Promise<Turnaround> {
  return send("POST", `/api/turnarounds/${id}/vggt`);
}

/** URL of extracted turnaround frame `idx`. */
export function turnaroundFrameUrl(id: number, idx: number): string {
  return `/api/turnarounds/${id}/frames/${idx}`;
}

/** Saves extracted turnaround frame `idx` onto the shelf as an imported finished picture. */
export function saveTurnaroundFrame(id: number, idx: number): Promise<Final> {
  return send("POST", `/api/turnarounds/${id}/frames/${idx}/save`);
}

/** URL of the generated `turnaround.mp4` video for turnaround `id`. */
export function turnaroundVideoUrl(id: number): string {
  return `/api/turnarounds/${id}/video`;
}

/** Fetches VGGT camera parameters JSON for turnaround `id`. */
export function fetchTurnaroundCameras(id: number): Promise<unknown> {
  return requestJson(`/api/turnarounds/${id}/vggt/cameras`);
}

export type MeshBackend = "trellis2" | "hunyuan3d" | "import";
export type RigBackend = "unirig" | "make-it-animatable" | "none";
export type Model3dFormat = "glb" | "fbx" | "vrm";
export type Model3dState =
  "waiting" | "meshing" | "rigging" | "ready" | "failed" | "cancelled";

/** A stored 3D character model (generated or imported). */
export interface Model3d {
  id: number;
  name: string;
  reading: string;
  character_id: number | null;
  source_picture: number | null;
  source_turnaround: number | null;
  mesh_backend: MeshBackend;
  rig_backend: RigBackend;
  format: Model3dFormat;
  rigged: boolean;
  /** Whether `raw.glb` exists on disk (required for re-rigging). */
  has_raw?: boolean;
  state: Model3dState;
  error: string | null;
  created: number;
  updated: number;
}

/** Lists 3D models, optionally filtered by `characterId`. */
export async function fetchModels3d(characterId?: number): Promise<Model3d[]> {
  const suffix =
    characterId === undefined ? "" : `?character_id=${characterId}`;
  return (
    (await requestJson<{ models?: Model3d[] }>(`/api/models-3d${suffix}`))
      .models ?? []
  );
}

/** Queues 3D model mesh generation + auto-rigging. */
export function generateModel3d(body: {
  name: string;
  reading?: string;
  character_id?: number | null;
  picture?: number;
  turnaround_id?: number;
  mesh_backend: "trellis2" | "hunyuan3d";
  rig_backend: RigBackend;
}): Promise<Model3d> {
  return send("POST", "/api/models-3d/generate", body);
}

/** Imports an external `.glb`, `.fbx`, or `.vrm` file as a 3D model. */
export async function importModel3d(
  file: File,
  opts?: { name?: string; reading?: string; character_id?: number },
): Promise<Model3d> {
  const params = new URLSearchParams({ filename: file.name });
  if (opts?.name !== undefined && opts.name.trim() !== "") {
    params.set("name", opts.name.trim());
  }
  if (opts?.reading !== undefined && opts.reading.trim() !== "") {
    params.set("reading", opts.reading.trim());
  }
  if (opts?.character_id !== undefined) {
    params.set("character_id", String(opts.character_id));
  }
  const response = await fetch(`/api/models-3d/import?${params.toString()}`, {
    method: "POST",
    headers: { "content-type": "application/octet-stream" },
    body: file,
  });
  if (!response.ok) {
    throw new Refused(response.status, await response.text());
  }
  return (await response.json()) as Model3d;
}

/** Updates a 3D model's name, reading, or linked character. */
export function updateModel3d(
  id: number,
  patch: { name?: string; reading?: string; character_id?: number | null },
): Promise<Model3d> {
  return send("PATCH", `/api/models-3d/${id}`, patch);
}

/** Deletes a 3D model and its files. */
export async function deleteModel3d(id: number): Promise<void> {
  await send("DELETE", `/api/models-3d/${id}`);
}

/** Re-runs auto-rigging on 3D model `id` with the chosen backend. */
export function rigModel3d(
  id: number,
  rigBackend: "unirig" | "make-it-animatable",
): Promise<Model3d> {
  return send("POST", `/api/models-3d/${id}/rig`, { rig_backend: rigBackend });
}

/** Download/load URL for 3D model `id` binary (`raw = true` fetches `raw.glb`). */
export function model3dFileUrl(id: number, raw = false): string {
  return `/api/models-3d/${id}/file${raw ? "?raw=1" : ""}`;
}

/** Thumbnail URL for 3D model `id`. */
export function model3dPreviewUrl(id: number): string {
  return `/api/models-3d/${id}/preview`;
}
