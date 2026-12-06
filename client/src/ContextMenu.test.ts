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
import { album } from "./lib/album.svelte";
import { applying } from "./lib/applying.svelte";
import { bundling } from "./lib/bundling.svelte";
import { dictionary } from "./lib/dictionary.svelte";
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { labeling } from "./lib/labeling.svelte";
import { loras } from "./lib/loras.svelte";
import { go } from "./lib/router.svelte";
import { selection } from "./lib/selection.svelte";
import { working } from "./lib/working.svelte";
import { showTab } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  album.labels = [];
  album.failed = null;
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
  await waitFor(() => expect(album.count).toBe(desk.album.length));
  await screen.findByRole("combobox", { name: "モデル" });
}

/** The cell of picture `id` among those of `region`. */
function cell(region: string, id: number): HTMLElement {
  return document.querySelector<HTMLElement>(
    `[data-region="${region}"] [data-cell][data-id="${id}"]`,
  )!;
}

/** The cell of picture `id` among those of `region`, once it is shown. */
async function shown(region: string, id: number): Promise<HTMLElement> {
  return waitFor(() => {
    const found = cell(region, id);
    expect(found).not.toBeNull();
    return found;
  });
}

function menu(): HTMLElement | null {
  return screen.queryByRole("menu", { name: "絵の操作" });
}

/** What the choice `item` is called, without the key told beside it and why it cannot be
 * done. */
function nameOf(item: Element | null): string | undefined {
  const copy = item?.cloneNode(true) as Element | undefined;
  copy?.querySelectorAll("kbd, .why").forEach((one) => one.remove());
  return copy?.textContent?.trim();
}

/** What the menu lists, a line before each choice that begins a group. */
function listed(): string[] {
  return [...menu()!.querySelectorAll("li")].flatMap((row) => {
    const name = nameOf(within(row).getByRole("menuitem"))!;
    return row.classList.contains("apart") ? ["—", name] : [name];
  });
}

/** Asks for the menu of `on` with the pointer's other button, at a place of the window. */
async function ask(on: HTMLElement, at = { clientX: 40, clientY: 60 }) {
  return fireEvent.contextMenu(on, at);
}

/** Presses the choice named `name` of the menu open. */
async function choose(name: string) {
  await fireEvent.click(within(menu()!).getByRole("menuitem", { name }));
}

function sent(desk: FakeDesk, method: string, path: string) {
  return desk.sent.filter((one) => one.method === method && one.path === path);
}

describe("the menu of a picture", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    selection.stop();
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    labeling.asked = null;
    applying.told = null;
    working.told = null;
    bundling.told = null;
    go("gacha");
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("opens on a candidate where the pointer asked, lists what is done with it as it stands, and asks for its finished picture, the keys back on its cell", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(3, 2);
    const [drawn, , waiting] = gacha.candidates;
    await opened(desk);
    const on = cell("candidates", drawn.id);

    expect(
      await ask(on, { clientX: 40, clientY: 60 }),
      "kept from the browser",
    ).toBe(false);
    expect(menu()!.style.left).toBe("40px");
    expect(menu()!.style.top).toBe("60px");
    expect(menu()!.parentElement, "over the page").toBe(document.body);
    expect(listed()).toEqual(["拡大", "本番出力", "条件を戻す"]);
    // the keys begin on its first choice
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("拡大"),
    );

    await choose("本番出力");
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(on);
    await waitFor(() =>
      expect(sent(desk, "POST", "/api/finals").map((one) => one.body)).toEqual([
        { candidate: drawn.id },
      ]),
    );

    // asked for: cancelled in the same place
    await waitFor(() =>
      expect(on.getAttribute("aria-label")).toContain("本番 待機中"),
    );
    await ask(on);
    expect(listed()).toEqual(["拡大", "本番を取り消す", "条件を戻す"]);
    await choose("本番を取り消す");
    const final = desk.finals[0];
    await waitFor(() =>
      expect(sent(desk, "POST", `/api/finals/${final.id}/cancel`)).toHaveLength(
        1,
      ),
    );

    // drawn: opened and saved
    desk.set(final.id, "done");
    await waitFor(() =>
      expect(on.getAttribute("aria-label")).toContain("本番 完成"),
    );
    await ask(on);
    expect(listed()).toEqual(["拡大", "本番を開く", "条件を戻す", "保存"]);
    const saved = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(() => {});
    await choose("保存");
    const link = saved.mock.contexts[0] as HTMLAnchorElement;
    expect([link.getAttribute("href"), link.download]).toEqual([
      `/api/finals/${final.id}/picture`,
      `image-desk-${final.id}.png`,
    ]);
    await ask(on);
    await choose("本番を開く");
    expect(await screen.findByRole("dialog", { name: /^本番/ })).toBeTruthy();
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() => expect(document.activeElement).toBe(on));

    // one not drawn has nothing of a finished picture; its conditions come back into the form
    const prompt = screen.getByLabelText("プロンプト") as HTMLTextAreaElement;
    expect(prompt.value).toBe("");
    await ask(cell("candidates", waiting.id));
    expect(listed()).toEqual(["拡大", "条件を戻す"]);
    await choose("条件を戻す");
    await waitFor(() => expect(prompt.value).toBe("a lighthouse"));
    // and it is looked at
    await ask(on);
    await choose("拡大");
    expect(
      await screen.findByRole("dialog", { name: "候補 1/3" }),
    ).toBeTruthy();
  });

  it("leaves the browser its own menu for the pointer with Shift", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(1);
    await opened(desk);
    expect(
      await fireEvent.contextMenu(cell("candidates", gacha.candidates[0].id), {
        shiftKey: true,
      }),
      "not kept from the browser",
    ).toBe(true);
    expect(menu()).toBeNull();
  });

  it("opens by the menu key and by Shift+F10, goes through its choices by the keys, and does the one pressed", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(2);
    await opened(desk);
    const on = cell("candidates", gacha.candidates[0].id);
    const active = () => nameOf(document.activeElement);
    on.focus();

    expect(await fireEvent.keyDown(on, { key: "F10" }), "F10 alone").toBe(true);
    expect(menu()).toBeNull();
    expect(await fireEvent.keyDown(on, { key: "F10", shiftKey: true })).toBe(
      false,
    );
    await waitFor(() => expect(active()).toBe("拡大"));
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(active()).toBe("本番出力");
    await fireEvent.keyDown(document.activeElement!, { key: "j" });
    expect(active()).toBe("条件を戻す");
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(active(), "no going round").toBe("条件を戻す");
    await fireEvent.keyDown(document.activeElement!, { key: "Home" });
    expect(active()).toBe("拡大");
    await fireEvent.keyDown(document.activeElement!, { key: "End" });
    await fireEvent.keyDown(document.activeElement!, { key: "k" });
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
    expect(active()).toBe("拡大");
    // the keys of the page are not its own while it is open: l moves to no other cell
    await fireEvent.keyDown(document.activeElement!, { key: "l" });
    expect(active()).toBe("拡大");
    expect(feed.current).toBe(gacha.candidates[0].id);
    // Esc closes it alone, the keys back on the cell
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(on);

    // the menu key; Enter presses the choice the keys are on, as a button is pressed
    expect(await fireEvent.keyDown(on, { key: "ContextMenu" })).toBe(false);
    await waitFor(() => expect(active()).toBe("拡大"));
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(
      document.activeElement?.getAttribute("aria-keyshortcuts"),
      "the key that does the same",
    ).toBe("f");
    await fireEvent.click(document.activeElement!);
    expect(menu()).toBeNull();
    await waitFor(() =>
      expect(sent(desk, "POST", "/api/finals")).toHaveLength(1),
    );
    expect(document.activeElement).toBe(on);
  });

  it("closes by a press outside it, when the page scrolls and when the window changes its size, the keys back on its cell, and is one at a time", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(2);
    await opened(desk);
    const [first, second] = gacha.candidates.map((one) =>
      cell("candidates", one.id),
    );

    for (const [how, close] of [
      ["a press outside", () => fireEvent.pointerDown(document.body)],
      ["the page scrolled", () => fireEvent.scroll(document)],
      ["the window resized", () => fireEvent(window, new Event("resize"))],
    ] as const) {
      await ask(first);
      expect(menu(), how).not.toBeNull();
      await waitFor(() =>
        expect(menu()!.contains(document.activeElement)).toBe(true),
      );
      await close();
      expect(menu(), how).toBeNull();
      expect(document.activeElement, how).toBe(first);
    }

    // a press on it, and what scrolls within it, leave it open
    await ask(first);
    await fireEvent.pointerDown(menu()!);
    await fireEvent.scroll(menu()!);
    expect(menu()).not.toBeNull();
    // asked for on another picture, it is that picture's alone
    await ask(second);
    expect(screen.getAllByRole("menu")).toHaveLength(1);
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(document.activeElement).toBe(second);
  });

  it("lists what is done with a finished picture of the desk's shelf in groups, keeps it, and deletes pictures consecutively without confirmation", async () => {
    const desk = new FakeDesk();
    const [oldest, older, newer] = [
      desk.shelved("gacha"),
      desk.shelved("gacha"),
      desk.shelved("gacha"),
    ];
    const waiting = desk.shelved("edit", { state: "waiting" });
    desk.inpaint = false;
    await opened(desk);
    await showTab("最近の棚");
    const on = await shown("finals", newer.id);

    await ask(on);
    expect(listed()).toEqual([
      "拡大",
      "加工へ渡す",
      "一部を描き直す",
      "差分を作る (img2img)",
      "—",
      "アルバムに入れる",
      "ラベル…",
      "キャラクターへ足す",
      "—",
      "2倍化",
      "背景を切り抜く",
      "3D ポーズを抽出 (SAM 3D Body)",
      "360 度ターンアラウンドを作成",
      "型・流れを当てる…",
      "—",
      "保存",
      "削除",
    ]);
    // what cannot be done stays in its place, with why, and does nothing
    const again = within(menu()!).getByRole("menuitem", {
      name: /一部を描き直す/,
    });
    expect(again.getAttribute("aria-disabled")).toBe("true");
    expect(again.textContent).toContain(
      "ComfyUIに描き直しのノードがありません",
    );
    await fireEvent.click(again);
    expect(menu()).not.toBeNull();
    expect(
      within(menu()!).getByRole("menuitem", { name: "削除" }).classList,
    ).toContain("danger");

    await choose("アルバムに入れる");
    await waitFor(() =>
      expect(desk.album.map((one) => one.id)).toEqual([newer.id]),
    );
    await waitFor(() => expect(on.dataset.album).toBe(""));
    // in the album: taken out in the same place, and not deleted while it is kept
    await ask(on);
    expect(listed()).toContain("アルバムから外す");
    expect(
      within(menu()!).getByRole("menuitem", { name: /^削除/ }).textContent,
    ).toContain("アルバムから外すと削除できます");
    await choose("アルバムから外す");
    await waitFor(() => expect(desk.album).toEqual([]));
    await waitFor(() => expect(on.dataset.album).toBeUndefined());

    // one still to be drawn is cancelled where one drawn is deleted
    await ask(cell("finals", waiting.id));
    expect(listed()).toEqual(["拡大", "—", "取り消す"]);
    await choose("取り消す");
    await waitFor(() =>
      expect(
        sent(desk, "POST", `/api/finals/${waiting.id}/cancel`),
      ).toHaveLength(1),
    );

    // deleting removes immediately without a confirmation modal, and consecutive deletes keep working
    await ask(on);
    await choose("削除");
    expect(screen.queryByRole("dialog", { name: "絵を削除" })).toBeNull();
    await waitFor(() => expect(cell("finals", newer.id)).toBeNull());
    expect(desk.finals.map((one) => one.id)).not.toContain(newer.id);
    await waitFor(() =>
      expect(
        (document.activeElement as HTMLElement).closest("[data-region=finals]"),
        "on a picture of the shelf still",
      ).not.toBeNull(),
    );

    // 2nd consecutive delete via keyboard context menu (Shift+F10 -> End -> click)
    const second = cell("finals", older.id);
    expect(second).not.toBeNull();
    second.focus();
    await fireEvent.keyDown(second, { key: "F10", shiftKey: true });
    await waitFor(() => expect(menu()).not.toBeNull());
    await fireEvent.keyDown(document.activeElement!, { key: "End" });
    expect(nameOf(document.activeElement)).toBe("削除");
    await fireEvent.click(document.activeElement!);
    expect(screen.queryByRole("dialog", { name: "絵を削除" })).toBeNull();
    await waitFor(() => expect(cell("finals", older.id)).toBeNull());
    expect(desk.finals.map((one) => one.id)).not.toContain(older.id);
    expect(cell("finals", oldest.id)).not.toBeNull();
  });

  it("tells above the shelf why a protected picture could not be deleted and then deletes another picture cleanly on /shelf", async () => {
    const desk = new FakeDesk();
    const kept = desk.shelved("gacha");
    const removable1 = desk.shelved("gacha");
    const removable2 = desk.shelved("gacha");
    desk.characters = [
      {
        id: 1,
        name: "Mia",
        reading: null,
        tags: "",
        description: "",
        pictures: [{ id: kept.id, name: null }],
        created: 0,
        updated: 0,
      } as never,
    ];
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });

    // Protected picture is rejected with 409 immediately (no confirmation dialog) and shows alert
    await ask(await shown("finals", kept.id));
    await choose("削除");
    expect(screen.queryByRole("dialog", { name: "絵を削除" })).toBeNull();
    expect((await screen.findByRole("alert")).textContent).toContain(
      "できませんでした: picture",
    );
    expect(cell("finals", kept.id)).not.toBeNull();

    // Deleting an unprotected picture right after clears the alert and removes it
    await ask(await shown("finals", removable2.id));
    await choose("削除");
    await waitFor(() => expect(cell("finals", removable2.id)).toBeNull());
    expect(screen.queryByRole("alert")).toBeNull();

    // Second consecutive unprotected delete on /shelf also works cleanly
    await ask(await shown("finals", removable1.id));
    await choose("削除");
    await waitFor(() => expect(cell("finals", removable1.id)).toBeNull());
    expect(desk.finals.map((one) => one.id)).toEqual([kept.id]);
    await waitFor(() =>
      expect(document.activeElement).toBe(cell("finals", kept.id)),
    );
  });

  it("does one thing with the one picture asked on while others are chosen on the shelf, which stay chosen", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    const on = await shown("finals", b.id);
    selection.toggle(a.id);
    await waitFor(() => expect(screen.getByText("1枚を選択")).toBeTruthy());

    await ask(on);
    await choose("2倍化");
    await waitFor(() =>
      expect(
        sent(desk, "POST", "/api/upscales").map((one) => one.body),
      ).toEqual([expect.objectContaining({ picture: b.id })]),
    );
    expect(
      await screen.findByText(
        "2倍化を頼みました（1枚）。できた絵は棚に並びます",
      ),
    ).toBeTruthy();
    expect(selection.ids, "what was chosen stays").toEqual([a.id]);

    // its labels alone, over the shelf
    await ask(on);
    await choose("ラベル…");
    expect(labeling.asked?.ids).toEqual([b.id]);
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() => expect(document.activeElement).toBe(on));
    expect(selection.on).toBe(true);

    // handed on to an edit, which is shown
    await ask(on);
    await choose("加工へ渡す");
    await waitFor(() =>
      expect(
        [...document.querySelectorAll<HTMLElement>("[data-input]")].map(
          (chip) => chip.dataset.input,
        ),
      ).toEqual([String(b.id)]),
    );
    expect(screen.getByRole("main").dataset.screen).toBe("edit");
  });

  it("takes a picture of the album out, asking first for one with labels, and names its deleting by the shelf", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    desk.labeled("Sky", [a.id]);
    desk.album.push({ id: b.id, added: 1, labels: [] });
    await opened(desk);
    go("album");
    await screen.findByRole("heading", { name: "アルバム" });
    const labelled = await shown("album", a.id);

    await ask(labelled);
    expect(listed().slice(4, 8)).toEqual([
      "—",
      "アルバムから外す",
      "ラベル…",
      "キャラクターへ足す",
    ]);
    const remove = within(menu()!).getByRole("menuitem", {
      name: /^棚から削除/,
    });
    expect(remove.getAttribute("aria-disabled")).toBe("true");
    expect(remove.classList).toContain("danger");
    await choose("アルバムから外す");
    const asked = await screen.findByRole("dialog", {
      name: "アルバムから外す",
    });
    expect(asked.textContent).toContain("ラベル「Sky」もはがれます");
    await fireEvent.click(within(asked).getByRole("button", { name: "外す" }));
    await waitFor(() =>
      expect(desk.album.map((one) => one.id)).toEqual([b.id]),
    );
    await waitFor(() => expect(cell("album", a.id)).toBeNull());

    // one without labels goes at once
    await ask(await shown("album", b.id));
    await choose("アルバムから外す");
    await waitFor(() => expect(desk.album).toEqual([]));
    expect(await screen.findByText(/アルバムはまだ空です/)).toBeTruthy();
  });

  it("ignores modifier chords while open and lets outside pointerdown move focus to another focusable control", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(2);
    await opened(desk);
    const first = cell("candidates", gacha.candidates[0].id);

    await ask(first);
    await waitFor(() => expect(nameOf(document.activeElement)).toBe("拡大"));
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(nameOf(document.activeElement)).toBe("本番出力");

    // Ctrl+K / Ctrl+J / Alt+ArrowLeft must not step the menu or swallow Alt navigation
    await fireEvent.keyDown(document.activeElement!, {
      key: "k",
      ctrlKey: true,
    });
    expect(nameOf(document.activeElement)).toBe("本番出力");
    await fireEvent.keyDown(document.activeElement!, {
      key: "j",
      ctrlKey: true,
    });
    expect(nameOf(document.activeElement)).toBe("本番出力");
    expect(
      await fireEvent.keyDown(document.activeElement!, {
        key: "ArrowLeft",
        altKey: true,
      }),
    ).toBe(true);
    expect(menu()).not.toBeNull();

    // Pressing on another focusable control closes the menu without ripping focus back to `first`
    const prompt = screen.getByLabelText("プロンプト");
    await fireEvent.pointerDown(prompt);
    expect(menu()).toBeNull();
    expect(document.activeElement).not.toBe(first);
  });
});
