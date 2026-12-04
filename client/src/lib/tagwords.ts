// The words the settings tell the tag dictionary and the overrides by.
import type { TagProgress, TagStatus, TagValues } from "./api";

/** Where the dictionary stands, as the settings show it. */
export type Standing =
  "none" | "current" | "outdated" | "running" | "failed" | "stopped";

/** Where `status` leaves the dictionary: a fetch running or ended badly first, then what is in
 * use. None fetched is a state of its own, not a failure. */
export function standing(status: TagStatus): Standing {
  const state = status.fetch.state;
  if (state === "running" || state === "failed" || state === "stopped") {
    return state;
  }
  if (status.installed === null) {
    return "none";
  }
  return status.current ? "current" : "outdated";
}

const STAGES: Record<NonNullable<TagProgress["stage"]>, string> = {
  fetching: "取得中",
  unpacking: "展開中",
  reading: "読み込み中",
  writing: "書き込み中",
  installing: "入れ替え中",
};

export function stageName(stage: NonNullable<TagProgress["stage"]>): string {
  return STAGES[stage];
}

const SOURCES: Record<string, string> = {
  taxonomy: "分類",
  translations: "日本語訳",
  groups: "タググループ",
  readings: "読みの辞書",
};

/** The name of the source `name`, as the settings tell it. */
export function sourceName(name: string): string {
  return SOURCES[name] ?? name;
}

const MB = 1024 * 1024;

/** How much of the stage is done: bytes as MB, rows as a count; nothing when it is not told. */
export function amount(progress: TagProgress): string {
  if (progress.total <= 0) {
    return "";
  }
  if (progress.stage === "fetching") {
    const mb = (bytes: number) => (bytes / MB).toFixed(1);
    return `${mb(progress.done)} / ${mb(progress.total)} MB`;
  }
  const count = (n: number) => n.toLocaleString("en-US");
  return `${count(progress.done)} / ${count(progress.total)} 件`;
}

/** What is sent for an override of `values`: each given, trimmed; null when every one is left
 * to the dictionary, which is to keep nothing. */
export function sent(values: {
  ja: string;
  reading: string;
  slot: string;
}): Partial<TagValues> | null {
  const kept: Partial<TagValues> = {};
  for (const field of ["ja", "reading", "slot"] as const) {
    const value = values[field].trim();
    if (value !== "") {
      kept[field] = value;
    }
  }
  return Object.keys(kept).length === 0 ? null : kept;
}
