/** What the server tells of itself (`GET /api/info`). */
export interface Info {
  /** The version of image-desk that answers. */
  version: string;
  /** Whether pictures are handed on to video-desk. */
  video_desk: boolean;
  /** Whether the restricted category dictionary is offered. */
  restricted_categories: boolean;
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
