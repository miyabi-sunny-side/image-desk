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

const MODELS = {
  comfyui_error: null,
  models: [
    {
      id: "sample-turbo",
      family: "anima",
      name: "Sample Turbo",
      available: true,
      missing: [],
      recommended: {
        width: 1024,
        height: 1024,
        steps: 10,
        cfg: 1,
        sampler: "euler",
        scheduler: "simple",
      },
      gacha: { steps: 5 },
    },
  ],
};

/** The server: the desk's info answers as `info` has it, its models always. */
function server(info: () => Response) {
  return vi.fn<typeof fetch>((input) =>
    Promise.resolve(
      String(input) === "/api/models"
        ? new Response(JSON.stringify(MODELS))
        : info(),
    ),
  );
}

function main(): HTMLElement {
  return screen.getByRole("main");
}

describe("App", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("keeps the header to the name and the menu, and opens on the models once the desk answers", async () => {
    vi.stubGlobal(
      "fetch",
      server(() => new Response(JSON.stringify(INFO))),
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
    const picker = await screen.findByRole("combobox", { name: "モデル" });
    expect((picker as HTMLSelectElement).value).toBe("sample-turbo");
  });

  it("tells a desk that does not answer and asks it again on retry", async () => {
    const answers = [
      new Response("", { status: 502 }),
      new Response(JSON.stringify(INFO)),
    ];
    const fetchMock = server(
      () => answers.shift() ?? new Response("", { status: 500 }),
    );
    vi.stubGlobal("fetch", fetchMock);

    render(App);

    expect(await screen.findByText("読み込みに失敗しました")).toBeTruthy();
    expect(main().dataset.state).toBe("error");

    await fireEvent.click(screen.getByRole("button", { name: "再試行" }));
    await waitFor(() => expect(main().dataset.state).toBe("ready"));
    expect(
      fetchMock.mock.calls.filter(([url]) => url === "/api/info"),
    ).toHaveLength(2);
    expect(screen.queryByText("読み込みに失敗しました")).toBeNull();
  });
});
