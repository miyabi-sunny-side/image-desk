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
  /** A share of the schedule, or the few steps of a distilled model. */
  gacha: { cut: number } | { steps: number };
}

export interface Models {
  /** Why ComfyUI could not tell which files it has, when it could not. */
  comfyui_error: string | null;
  models: Model[];
}

async function requestJson<T>(url: string, signal?: AbortSignal): Promise<T> {
  const response = await fetch(url, { signal });
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}`);
  }
  return (await response.json()) as T;
}

export function fetchInfo(signal?: AbortSignal): Promise<Info> {
  return requestJson("/api/info", signal);
}

export function fetchModels(signal?: AbortSignal): Promise<Models> {
  return requestJson("/api/models", signal);
}
