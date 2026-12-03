import { afterEach, describe, expect, it, vi } from "vitest";

import { desk, loadDesk } from "./desk.svelte";

const INFO = {
  version: "0.1.0",
  video_desk: true,
  restricted_categories: false,
};

function answer(payload: unknown, status = 200): Response {
  return new Response(JSON.stringify(payload), { status });
}

describe("desk", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("holds what the server tells of itself once it answers", async () => {
    let reply!: (response: Response) => void;
    const fetchMock = vi.fn<typeof fetch>().mockReturnValue(
      new Promise((resolve) => {
        reply = resolve;
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const loading = loadDesk();
    expect(desk.state).toBe("loading");
    expect(fetchMock).toHaveBeenCalledWith("/api/info", expect.anything());

    reply(answer(INFO));
    await loading;
    expect(desk.state).toBe("ready");
    expect(desk.info).toEqual(INFO);
  });

  it("tells a failed answer and keeps nothing of it, until a retry succeeds", async () => {
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(answer("", 500))
      .mockRejectedValueOnce(new TypeError("offline"))
      .mockResolvedValueOnce(answer({ ...INFO, video_desk: false }));
    vi.stubGlobal("fetch", fetchMock);

    await loadDesk();
    expect(desk.state).toBe("error");
    expect(desk.info).toBeNull();

    await loadDesk();
    expect(desk.state).toBe("error");

    await loadDesk();
    expect(desk.state).toBe("ready");
    expect(desk.info?.video_desk).toBe(false);
  });
});
