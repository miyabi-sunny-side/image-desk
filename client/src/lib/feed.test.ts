import { waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import { FakeDesk } from "../fakeDesk";
import { AGAIN, Feed, GACHA_PAGE } from "./feed.svelte";

/** How often `desk` was asked for the gachas. */
function reads(desk: FakeDesk): number {
  return desk.fetch.mock.calls.filter(([url]) =>
    String(url).startsWith("/api/gachas?"),
  ).length;
}

describe("the feed", () => {
  const feeds: Feed[] = [];

  function started(desk: FakeDesk): Feed {
    vi.stubGlobal("fetch", desk.fetch);
    const feed = new Feed();
    feeds.push(feed);
    void feed.start();
    return feed;
  }

  afterEach(() => {
    for (const feed of feeds.splice(0)) {
      feed.stop();
    }
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("reads the lists again when the queue tells of a change, and only then", async () => {
    const desk = new FakeDesk();
    desk.gacha(2, 0);
    const feed = started(desk);
    await waitFor(() => expect(feed.state).toBe("ready"));
    expect(reads(desk)).toBe(1);
    expect(feed.gachas[0].candidates.map((c) => c.state)).toEqual([
      "waiting",
      "waiting",
    ]);

    desk.set(desk.gachas[0].candidates[0].id, "done");
    await waitFor(() =>
      expect(feed.gachas[0].candidates[0].state).toBe("done"),
    );
    expect(reads(desk)).toBe(2);
    // the long poll waits again, and nothing is read meanwhile
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(reads(desk)).toBe(2);
  });

  it("tells a desk that went away, and reads again once it is back", async () => {
    const desk = new FakeDesk();
    const feed = started(desk);
    await waitFor(() => expect(feed.state).toBe("ready"));
    vi.useFakeTimers();

    desk.queueDown = true;
    desk.bump();
    await vi.waitFor(() => expect(feed.offline).toBe(true));
    desk.queueDown = false;
    desk.gacha(1);
    desk.revision += 1;
    await vi.advanceTimersByTimeAsync(AGAIN);
    await vi.waitFor(() => expect(feed.offline).toBe(false));
    await vi.waitFor(() => expect(feed.gachas).toHaveLength(1));
  });

  it("tells a desk it could not read at first", async () => {
    const desk = new FakeDesk();
    desk.queueDown = true;
    const feed = started(desk);
    await waitFor(() => expect(feed.state).toBe("error"));
  });

  it("reads the older gachas page by page, and keeps all it shows when it reads again", async () => {
    const desk = new FakeDesk();
    for (let n = 0; n < GACHA_PAGE + 3; n += 1) {
      desk.gacha(1);
    }
    const feed = started(desk);
    await waitFor(() => expect(feed.state).toBe("ready"));
    expect(feed.gachas).toHaveLength(GACHA_PAGE);
    expect(feed.moreGachas).toBe(true);

    await feed.moreOfGachas();
    expect(feed.gachas).toHaveLength(GACHA_PAGE + 3);
    expect(feed.moreGachas).toBe(false);
    expect(new Set(feed.gachas.map((gacha) => gacha.id)).size).toBe(
      GACHA_PAGE + 3,
    );

    desk.bump();
    await waitFor(() => expect(reads(desk)).toBe(3));
    expect(feed.gachas).toHaveLength(GACHA_PAGE + 3);
  });
});
