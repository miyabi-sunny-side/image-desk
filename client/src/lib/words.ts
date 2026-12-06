// The words the page tells the pictures by.
import type { Candidate, JobState } from "./api";

const STATES: Record<JobState, string> = {
  waiting: "待機中",
  running: "生成中",
  done: "完成",
  failed: "失敗",
  cancelled: "取り消し",
};

const FINAL_STATES: Record<JobState, string> = {
  waiting: "描画待ち",
  running: "描画中",
  done: "描画済",
  failed: "描画失敗",
  cancelled: "描画取り消し",
};

/** Where a candidate or a finished picture stands, in a word. */
export function stateName(state: JobState): string {
  return STATES[state];
}

/** Where a finished drawing of a candidate stands, in a short phrase. */
export function finalStateName(state: JobState): string {
  return FINAL_STATES[state];
}

/** The name of the candidate at `index` of `total`: its place, its seed, where it stands
 * (with why it failed) and where its finished picture stands. */
export function cellLabel(
  candidate: Candidate,
  index: number,
  total: number,
): string {
  let label = `${index + 1}/${total} seed ${candidate.seed} ${stateName(candidate.state)}`;
  if (candidate.state === "failed" && candidate.error !== null) {
    label += `: ${candidate.error}`;
  }
  if (candidate.final !== null) {
    label += `、${finalStateName(candidate.final.state)}`;
  }
  return label;
}

/** How many candidates have been drawn, are still to be, failed and were cancelled. */
export function counts(candidates: readonly Candidate[]): {
  done: number;
  open: number;
  failed: number;
  cancelled: number;
  total: number;
} {
  const of = (...states: JobState[]) =>
    candidates.filter((candidate) => states.includes(candidate.state)).length;
  return {
    done: of("done"),
    open: of("waiting", "running"),
    failed: of("failed"),
    cancelled: of("cancelled"),
    total: candidates.length,
  };
}

/** The longest side of a draft, as the desk keeps it (src/picture.rs). */
const DRAFT_LONGEST = 384;

/** The size of the draft of a picture `width` by `height`: shrunk to its longest side 384. */
export function draftSize(width: number, height: number): [number, number] {
  const longest = Math.max(width, height);
  if (longest <= DRAFT_LONGEST) {
    return [width, height];
  }
  const scaled = (side: number) =>
    Math.max(1, Math.round((side * DRAFT_LONGEST) / longest));
  return [scaled(width), scaled(height)];
}

const two = (n: number) => String(n).padStart(2, "0");

/** When `time` was, as of `now` (both Unix time in milliseconds): the time on the same day,
 * the day as well in the same year, else the year too. */
export function when(time: number, now: number): string {
  const at = new Date(time);
  const today = new Date(now);
  const clock = `${two(at.getHours())}:${two(at.getMinutes())}`;
  if (at.getFullYear() !== today.getFullYear()) {
    return `${at.getFullYear()}/${two(at.getMonth() + 1)}/${two(at.getDate())} ${clock}`;
  }
  if (at.getMonth() !== today.getMonth() || at.getDate() !== today.getDate()) {
    return `${at.getMonth() + 1}/${at.getDate()} ${clock}`;
  }
  return clock;
}

/** `time` (Unix time in milliseconds) as its date and time, in full. */
export function onDate(time: number): string {
  const at = new Date(time);
  return `${at.getFullYear()}/${two(at.getMonth() + 1)}/${two(at.getDate())} ${two(at.getHours())}:${two(at.getMinutes())}`;
}

/** How many posts a tag has, short: in 万 from ten thousand. */
export function postCount(posts: number): string {
  if (posts < 10_000) {
    return posts.toLocaleString("en-US");
  }
  const man = posts / 10_000;
  return man < 10 ? `${man.toFixed(1)}万` : `${Math.round(man)}万`;
}
