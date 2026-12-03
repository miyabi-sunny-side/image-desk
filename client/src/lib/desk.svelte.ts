import { fetchInfo, type Info } from "./api";

export type DeskState = "loading" | "error" | "ready";

const current = $state<{ state: DeskState; info: Info | null }>({
  state: "loading",
  info: null,
});

/** What the server told of itself, shared by every part of the page. */
export const desk = {
  get state(): DeskState {
    return current.state;
  },
  get info(): Info | null {
    return current.info;
  },
};

let controller: AbortController | undefined;

/** Asks the server what it is; a request still under way is given up for this one. */
export async function loadDesk(): Promise<void> {
  controller?.abort();
  const mine = new AbortController();
  controller = mine;
  current.state = "loading";
  try {
    current.info = await fetchInfo(mine.signal);
    current.state = "ready";
  } catch {
    if (mine.signal.aborted) {
      return;
    }
    current.info = null;
    current.state = "error";
  }
}
