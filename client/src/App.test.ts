import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import App from "./App.svelte";

const INFO = {
  version: "0.1.0",
  video_desk: false,
  restricted_categories: false,
};

function main(): HTMLElement {
  return screen.getByRole("main");
}

describe("App", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("keeps the header to the name and the menu, and opens once the desk answers", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn<typeof fetch>()
        .mockResolvedValue(new Response(JSON.stringify(INFO))),
    );

    render(App);

    const header = screen.getByRole("banner");
    const title = header.querySelector('a[href="/"]');
    expect(title?.textContent).toBe("image-desk");
    expect(screen.getByRole("button", { name: "メニュー" })).toBeTruthy();
    expect(header.querySelectorAll("a, button")).toHaveLength(2);
    expect(main().dataset.state).toBe("loading");
    expect(screen.getByText("読み込み中…")).toBeTruthy();

    await waitFor(() => expect(main().dataset.state).toBe("ready"));
    expect(main().textContent?.trim()).toBe("");
  });

  it("tells a desk that does not answer and asks it again on retry", async () => {
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(new Response("", { status: 502 }))
      .mockResolvedValueOnce(new Response(JSON.stringify(INFO)));
    vi.stubGlobal("fetch", fetchMock);

    render(App);

    expect(await screen.findByText("読み込みに失敗しました")).toBeTruthy();
    expect(main().dataset.state).toBe("error");

    await fireEvent.click(screen.getByRole("button", { name: "再試行" }));
    await waitFor(() => expect(main().dataset.state).toBe("ready"));
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(screen.queryByText("読み込みに失敗しました")).toBeNull();
  });
});
