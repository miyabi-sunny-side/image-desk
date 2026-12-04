import { afterEach, describe, expect, it, vi } from "vitest";

import { FakeDesk } from "../fakeDesk";
import { Dictionary, IDLE, POLL } from "./dictionary.svelte";

describe("the dictionary of the page", () => {
  const followed: Dictionary[] = [];

  afterEach(() => {
    for (const one of followed.splice(0)) {
      one.stop();
    }
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("asks every while, more often while a fetch runs, also one started elsewhere", async () => {
    const desk = new FakeDesk();
    vi.stubGlobal("fetch", desk.fetch);
    vi.useFakeTimers();
    const dictionary = new Dictionary();
    followed.push(dictionary);
    const asked = () =>
      desk.fetch.mock.calls.filter(([url]) => url === "/api/tags/dictionary")
        .length;
    dictionary.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(asked()).toBe(1);
    expect(dictionary.running).toBe(false);

    // started by another page: seen within the while
    desk.fetching({ state: "running", stage: "fetching", done: 1, total: 4 });
    await vi.advanceTimersByTimeAsync(IDLE);
    expect(asked()).toBe(2);
    expect(dictionary.running).toBe(true);
    expect(dictionary.share).toBe(0.25);
    await vi.advanceTimersByTimeAsync(POLL);
    expect(asked()).toBe(3);

    desk.fetching({ state: "done" });
    await vi.advanceTimersByTimeAsync(POLL);
    expect(dictionary.running).toBe(false);
    await vi.advanceTimersByTimeAsync(POLL);
    expect(asked(), "not often once it ended").toBe(4);

    dictionary.stop();
    await vi.advanceTimersByTimeAsync(IDLE * 2);
    expect(asked()).toBe(4);
  });
});
