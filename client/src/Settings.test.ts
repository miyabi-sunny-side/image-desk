// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import App from "./App.svelte";
import { FakeDesk } from "./fakeDesk";
import { dictionary } from "./lib/dictionary.svelte";
import { feed } from "./lib/feed.svelte";
import { go, router } from "./lib/router.svelte";
import { rail, toScreen } from "./shell";

/** The page on `desk`, on the settings. */
async function settings(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  go("settings");
  await screen.findByRole("heading", { name: "設定", level: 1 });
  await waitFor(() => expect(dictionary.state).toBe("ready"));
}

function section(name: string): HTMLElement {
  return screen.getByRole("region", { name });
}

function sent(path: string, desk: FakeDesk) {
  return desk.sent.filter((one) => one.path === path);
}

describe("the settings", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("open from the rail at a path of their own, and Back goes to the gachas", async () => {
    const desk = new FakeDesk();
    vi.stubGlobal("fetch", desk.fetch);
    render(App);
    await waitFor(() =>
      expect(screen.getByRole("main").dataset.state).toBe("ready"),
    );
    await toScreen("設定");
    const title = await screen.findByRole("heading", {
      name: "設定",
      level: 1,
    });
    expect(window.location.pathname).toBe("/settings");
    expect(document.activeElement).toBe(title);
    expect(screen.queryByRole("button", { name: "ガチャを回す" })).toBeNull();
    // the rail tells the screen shown
    expect(
      within(rail())
        .getByRole("link", { name: "設定" })
        .getAttribute("aria-current"),
    ).toBe("page");

    window.history.back();
    await waitFor(() => expect(router.screen).toBe("gacha"));
    expect(window.location.pathname).toBe("/");
    expect(
      await screen.findByRole("button", { name: "ガチャを回す" }),
    ).toBeTruthy();
  });

  it("tell a dictionary not fetched as a state of its own, and fetch it, its progress told", async () => {
    const desk = new FakeDesk();
    await settings(desk);
    const part = section("タグ辞典");
    expect(part.dataset.standing).toBe("none");
    expect(within(part).getByText("未取得")).toBeTruthy();
    expect(within(part).queryByRole("alert")).toBeNull();
    // nothing to remove yet: what removes it is not there
    expect(within(part).queryByRole("button", { name: "削除" })).toBeNull();
    expect(within(part).getByText("分類")).toBeTruthy();
    expect(within(part).getByText("CC BY 4.0")).toBeTruthy();
    expect(within(part).getByText("隠す")).toBeTruthy();

    await fireEvent.click(within(part).getByRole("button", { name: "取得" }));
    expect(sent("/api/tags/dictionary/fetch", desk)).toHaveLength(1);
    desk.fetching({
      state: "running",
      stage: "fetching",
      source: "taxonomy",
      done: 12_582_912,
      total: 41_943_040,
    });
    await waitFor(
      () =>
        expect(within(part).getByRole("status").textContent).toContain(
          "12.0 / 40.0 MB",
        ),
      { timeout: 3000 },
    );
    expect(part.dataset.standing).toBe("running");
    expect(within(part).getByRole("status").textContent).toContain("分類");
    // the band at the top tells it on any screen
    expect(screen.getByRole("banner").textContent).toContain("辞典 取得中 30%");
    expect(
      within(part).queryByRole("button", { name: "取得" }),
      "a fetch running is stopped, not started again",
    ).toBeNull();

    desk.fetching({ state: "done" });
    desk.installed(true);
    await waitFor(() => expect(part.dataset.standing).toBe("current"), {
      timeout: 3000,
    });
    expect(within(part).getByText("導入済み（最新）")).toBeTruthy();
    expect(within(part).getByText("152,648 語")).toBeTruthy();
    // nothing to tell: no bar over a screen that is no desk
    expect(screen.queryByRole("banner")).toBeNull();
    // the newest is here: nothing to fetch, and what removes it is there
    expect(within(part).queryByRole("button", { name: "更新" })).toBeNull();
    expect(within(part).getByRole("button", { name: "削除" })).toBeTruthy();
  });

  it("tell a newer version, a fetch that failed and one stopped, and stop one running", async () => {
    const desk = new FakeDesk();
    desk.installed(false);
    await settings(desk);
    const part = section("タグ辞典");
    expect(part.dataset.standing).toBe("outdated");
    expect(
      within(part).getByText("導入済み・新しいバージョンがあります"),
    ).toBeTruthy();
    expect(
      (within(part).getByRole("button", { name: "更新" }) as HTMLButtonElement)
        .disabled,
    ).toBe(false);

    desk.fetching({ state: "failed", error: "taxonomy: connection refused" });
    await dictionary.load();
    await waitFor(() => expect(part.dataset.standing).toBe("failed"));
    expect(within(part).getByRole("alert").textContent).toContain(
      "taxonomy: connection refused",
    );

    desk.fetching({
      state: "running",
      stage: "writing",
      done: 52000,
      total: 171768,
    });
    await dictionary.load();
    await waitFor(() => expect(part.dataset.standing).toBe("running"));
    expect(within(part).getByRole("status").textContent).toContain(
      "書き込み中",
    );
    await fireEvent.click(within(part).getByRole("button", { name: "中止" }));
    expect(sent("/api/tags/dictionary/cancel", desk)).toHaveLength(1);
    await waitFor(() => expect(part.dataset.standing).toBe("stopped"));
    expect(
      within(part).getByText("取得を中止しました。辞典は前のままです。"),
    ).toBeTruthy();
  });

  it("remove the dictionary after asking, Cancel first", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await settings(desk);
    const part = section("タグ辞典");
    const remove = within(part).getByRole("button", { name: "削除" });
    await fireEvent.click(remove);
    expect(document.activeElement?.textContent?.trim()).toBe("キャンセル");
    await fireEvent.click(screen.getByRole("button", { name: "キャンセル" }));
    expect(sent("/api/tags/dictionary", desk)).toHaveLength(0);
    await waitFor(() => expect(document.activeElement).toBe(remove));
    await fireEvent.click(remove);
    await fireEvent.click(screen.getByRole("button", { name: "削除する" }));
    await waitFor(() => expect(part.dataset.standing).toBe("none"));
    expect(sent("/api/tags/dictionary", desk)[0].method).toBe("DELETE");
  });

  it("find a tag, keep the user's name and reading, change them, and let them go", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await settings(desk);
    const part = section("タグの上書き");
    expect(within(part).getByText("上書きした語はまだありません")).toBeTruthy();

    const search = within(part).getByRole("combobox", {
      name: "語を探して直す",
    });
    search.focus();
    await fireEvent.input(search, { target: { value: "hair" } });
    const list = await within(part).findByRole("listbox");
    expect(
      within(list)
        .getAllByRole("option")
        .map((option) => option.textContent?.trim().split(/\s+/)[0]),
    ).toEqual(["red_hair", "long_hair"]);
    await fireEvent.keyDown(search, { key: "ArrowDown" });
    expect(search.getAttribute("aria-activedescendant")).toBe(
      "override-search-option-1",
    );
    await fireEvent.keyDown(search, { key: "ArrowUp" });
    await fireEvent.keyDown(search, { key: "Enter" });

    // the user's values beside the dictionary's
    const editor = await screen.findByRole("dialog", { name: "red_hair" });
    expect(await within(editor).findByText("辞典: 赤髪")).toBeTruthy();
    expect(within(editor).getByText("辞典: あかがみ")).toBeTruthy();
    const ja = await within(editor).findByLabelText("日本語の名前");
    expect(document.activeElement).toBe(ja);
    await fireEvent.input(ja, { target: { value: "あかい髪" } });
    await fireEvent.input(within(editor).getByLabelText("読み（かな）"), {
      target: { value: "あかいかみ" },
    });
    await fireEvent.click(within(editor).getByRole("button", { name: "保存" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(sent("/api/tags/overrides", desk)[0]).toEqual({
      method: "PUT",
      path: "/api/tags/overrides",
      body: { name: "red_hair", ja: "あかい髪", reading: "あかいかみ" },
    });
    const row = await waitFor(() => {
      const found = part.querySelector<HTMLElement>(
        '[data-override="red_hair"]',
      );
      expect(found).not.toBeNull();
      return found!;
    });
    expect(row.textContent).toContain("あかい髪（あかいかみ）");
    expect(row.textContent).toContain("辞典: 赤髪（あかがみ）");
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(row).getByRole("button", { name: "red_hair を直す" }),
      ),
    );

    // changed: the slot chosen, the reading in kana refused when it is not
    await fireEvent.click(
      within(row).getByRole("button", { name: "red_hair を直す" }),
    );
    const again = await screen.findByRole("dialog", { name: "red_hair" });
    const reading = await within(again).findByLabelText("読み（かな）");
    expect((reading as HTMLInputElement).value).toBe("あかいかみ");
    await fireEvent.input(reading, { target: { value: "akai" } });
    await fireEvent.click(within(again).getByRole("button", { name: "保存" }));
    expect(
      await within(again).findByText(
        "保存できませんでした: reading: write it in kana",
      ),
    ).toBeTruthy();
    await fireEvent.input(reading, { target: { value: "" } });
    await fireEvent.change(within(again).getByLabelText("分類"), {
      target: { value: "pose:expression" },
    });
    await fireEvent.click(within(again).getByRole("button", { name: "保存" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(sent("/api/tags/overrides", desk).at(-1)?.body).toEqual({
      name: "red_hair",
      ja: "あかい髪",
      slot: "pose:expression",
    });

    // let go of, after asking
    const kept = part.querySelector<HTMLElement>('[data-override="red_hair"]')!;
    await fireEvent.click(
      within(kept).getByRole("button", { name: "red_hair の上書きを削除" }),
    );
    expect(document.activeElement?.textContent?.trim()).toBe("キャンセル");
    await fireEvent.click(screen.getByRole("button", { name: "削除する" }));
    await waitFor(() =>
      expect(
        within(part).getByText("上書きした語はまだありません"),
      ).toBeTruthy(),
    );
    expect(sent("/api/tags/overrides", desk).at(-1)?.method).toBe("DELETE");
  });

  it("do not choose a tag by the Enter of an IME, and keep nothing left empty", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await settings(desk);
    const search = screen.getByRole("combobox", { name: "語を探して直す" });
    search.focus();
    await fireEvent.input(search, { target: { value: "smile" } });
    await screen.findByRole("listbox");
    await fireEvent.keyDown(search, { key: "Enter", isComposing: true });
    await fireEvent.keyDown(search, { key: "Enter", keyCode: 229 });
    expect(screen.queryByRole("dialog")).toBeNull();
    // Escape closes the list, and leaves the field where it is
    await fireEvent.keyDown(search, { key: "Escape" });
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(document.activeElement).toBe(search);

    await fireEvent.keyDown(search, { key: "ArrowDown" });
    await fireEvent.keyDown(search, { key: "Enter" });
    const editor = await screen.findByRole("dialog", { name: "smile" });
    await within(editor).findByLabelText("日本語の名前");
    await fireEvent.click(within(editor).getByRole("button", { name: "保存" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(sent("/api/tags/overrides", desk)).toHaveLength(0);
  });

  it("read the overrides again once a dictionary comes, with what it says of them", async () => {
    const desk = new FakeDesk();
    desk.own = [
      { name: "red_hair", values: { ja: "赤い髪", reading: null, slot: null } },
    ];
    await settings(desk);
    const row = () =>
      section("タグの上書き").querySelector<HTMLElement>(
        '[data-override="red_hair"]',
      );
    await waitFor(() => expect(row()?.textContent).toContain("自分の語"));
    desk.installed(true);
    await dictionary.load();
    await waitFor(() => expect(row()?.textContent).toContain("辞典: 赤髪"));
  });

  it("shows loading state rather than a false error while Civitai key status is pending", async () => {
    const desk = new FakeDesk();
    let resolveCivitai!: (response: Response) => void;
    const baseFetch = desk.fetch;
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        if (url === "/api/civitai" && (init?.method ?? "GET") === "GET") {
          return new Promise<Response>((resolve) => {
            resolveCivitai = resolve;
          });
        }
        return baseFetch(input, init);
      }),
    );
    render(App);
    await waitFor(() =>
      expect(screen.getByRole("main").dataset.state).toBe("ready"),
    );
    go("settings");
    await screen.findByRole("heading", { name: "設定", level: 1 });
    const part = section("CivitaiのAPIキー");
    expect(within(part).queryByText("読み込めませんでした")).toBeNull();
    expect(within(part).getByText("読み込み中…")).toBeTruthy();

    resolveCivitai(
      new Response(JSON.stringify({ key: false }), {
        status: 200,
        headers: { "content-type": "application/json" },
      }),
    );
    await waitFor(() => expect(within(part).getByText("未登録")).toBeTruthy());
  });
});
