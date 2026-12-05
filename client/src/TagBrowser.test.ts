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
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { panels } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await screen.findByRole("combobox", { name: "モデル" });
  await waitFor(() => expect(dictionary.state).toBe("ready"));
}

function field(label = "プロンプト"): HTMLTextAreaElement {
  return screen.getByLabelText(label) as HTMLTextAreaElement;
}

/** Writes `text` into a field as a paste would, the caret at its end. */
async function write(text: string, label = "プロンプト") {
  const area = field(label);
  area.focus();
  area.value = text;
  area.setSelectionRange(text.length, text.length);
  await fireEvent.input(area, { inputType: "insertFromPaste" });
}

function browser(): HTMLElement {
  return screen.getByRole("dialog", { name: "分類から語を選ぶ" });
}

/** The words shown, each with whether it is in the field. */
function words(): [string, boolean][] {
  return [...browser().querySelectorAll<HTMLElement>("[data-word]")].map(
    (word) => [
      word.querySelector(".name")?.textContent ?? "",
      word.getAttribute("aria-pressed") === "true",
    ],
  );
}

function word(name: string): HTMLElement {
  const found = [
    ...browser().querySelectorAll<HTMLElement>("[data-word]"),
  ].find((one) => one.querySelector(".name")?.textContent === name);
  if (found === undefined) {
    throw new Error(`no word ${name}`);
  }
  return found;
}

async function openBrowser(label = "プロンプト") {
  const buttons = screen.getAllByRole("button", { name: "分類から語を選ぶ" });
  await fireEvent.click(buttons[label === "プロンプト" ? 0 : 1]);
  await waitFor(() => expect(words().length).toBeGreaterThan(0));
}

describe("the words by their categories", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    panels.tags = false;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("names the categories and slots in Japanese, and puts a word chosen in at the caret, marked, and out when chosen again", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await write("sky, ");
    await openBrowser();
    expect(browser().textContent).toContain("プロンプトへ");
    const places = [
      ...browser().querySelectorAll<HTMLElement>("[data-place]"),
    ].map((place) => place.textContent);
    expect(places).toEqual([
      "LoRA",
      "外見",
      "髪",
      "ポーズ",
      "表情",
      "背景",
      "場所",
    ]);
    expect(document.activeElement?.textContent, "the keys are on it").toBe(
      "髪",
    );
    expect(words()).toEqual([
      ["red hair", false],
      ["long hair", false],
    ]);

    await fireEvent.click(word("red hair"));
    expect(field().value).toBe("sky, red hair, ");
    expect(form.draft.positive).toBe("sky, red hair, ");
    expect(words()[0]).toEqual(["red hair", true]);
    expect(document.activeElement, "the panel keeps the keys").toBe(
      word("red hair"),
    );
    await fireEvent.click(word("long hair"));
    expect(field().value).toBe("sky, red hair, long hair, ");

    // chosen again, out it goes
    await fireEvent.click(word("red hair"));
    expect(field().value).toBe("sky, long hair, ");
    expect(words()[0]).toEqual(["red hair", false]);
  });

  it("goes into the field used last, opened by Ctrl+/ from it or t from the gachas, and closes back to it", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await write("", "ネガティブ");
    expect(
      await fireEvent.keyDown(field("ネガティブ"), { key: "/", ctrlKey: true }),
    ).toBe(false);
    await waitFor(() => expect(words().length).toBeGreaterThan(0));
    expect(browser().textContent).toContain("ネガティブへ");
    await fireEvent.click(word("long hair"));
    expect(field("ネガティブ").value).toBe("long hair, ");
    expect(field().value).toBe("");

    await fireEvent.keyDown(word("long hair"), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(field("ネガティブ"));

    // from the gachas, by t
    field("ネガティブ").blur();
    await fireEvent.keyDown(document.body, { key: "t" });
    await waitFor(() => expect(words().length).toBeGreaterThan(0));
    // Ctrl+/ from within closes it
    await fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "/",
      ctrlKey: true,
    });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("moves among the slots and the words by the keys, Vim's too, and to the filter by /", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await openBrowser();
    const current = () =>
      browser().querySelector("[aria-current=true]")?.textContent;
    const focused = () => document.activeElement as HTMLElement;
    expect(current()).toBe("髪");
    expect(await fireEvent.keyDown(focused(), { key: "j" })).toBe(false);
    expect(current()).toBe("ポーズ");
    await waitFor(() => expect(focused().textContent).toBe("ポーズ"));
    await fireEvent.keyDown(focused(), { key: "j" });
    await waitFor(() => expect(focused().textContent).toBe("表情"));
    await waitFor(() => expect(words()).toEqual([["smile", false]]));
    await fireEvent.keyDown(focused(), { key: "k" });
    await fireEvent.keyDown(focused(), { key: "ArrowUp" });
    await waitFor(() => expect(focused().textContent).toBe("髪"));
    await waitFor(() => expect(words().length).toBe(2));

    await fireEvent.keyDown(focused(), { key: "l" });
    expect(focused()).toBe(word("red hair"));
    await fireEvent.keyDown(focused(), { key: "j" });
    expect(focused()).toBe(word("long hair"));
    await fireEvent.keyDown(focused(), { key: "ArrowDown" });
    expect(focused(), "no going past the last").toBe(word("long hair"));
    await fireEvent.keyDown(focused(), { key: "h" });
    expect(focused().textContent).toBe("髪");
    await fireEvent.keyDown(focused(), { key: "/" });
    expect(focused().id).toBe("tag-browser-filter");
  });

  it("narrows the words of the slot, or looks in the whole dictionary", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await openBrowser();
    const filter = screen.getByRole("searchbox", { name: "語を絞り込む" });
    await fireEvent.input(filter, { target: { value: "long" } });
    await waitFor(() => expect(words()).toEqual([["long hair", false]]));

    await fireEvent.input(filter, { target: { value: "sun" } });
    await waitFor(() => expect(words()).toEqual([]));
    expect(browser().textContent).toContain("当たる語がありません");
    await fireEvent.click(
      within(browser()).getByRole("button", { name: "辞典全体" }),
    );
    await waitFor(() => expect(words()).toEqual([["sunset", false]]));
    expect(word("sunset").textContent, "with its slot").toContain("場所");

    // Escape clears what is typed first, then closes
    await fireEvent.keyDown(filter, { key: "Escape" });
    expect((filter as HTMLInputElement).value).toBe("");
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("reads more of a slot that holds many", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    desk.more = Array.from({ length: 60 }, (_, index) => [
      `hair_${String(index).padStart(2, "0")}`,
      `髪${index}`,
      `かみ${index}`,
      "appearance:hair",
    ]);
    await opened(desk);
    await openBrowser();
    expect(words()).toHaveLength(50);
    const more = within(browser()).getByRole("button", {
      name: /続きを読み込む/,
    });
    expect(more.textContent).toContain("あと12");
    await fireEvent.click(more);
    await waitFor(() => expect(words()).toHaveLength(62));
    expect(
      within(browser()).queryByRole("button", { name: /続きを読み込む/ }),
    ).toBeNull();
    await waitFor(() =>
      expect(browser().textContent, "the end is told").toContain(
        "ここまで（62語）",
      ),
    );
    await waitFor(() =>
      expect(document.activeElement, "the keys go on from the first read").toBe(
        browser().querySelector('[data-word="50"]'),
      ),
    );
  });

  it("opens the override of a word, and makes a word of one's own", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await openBrowser();
    await fireEvent.keyDown(document.activeElement!, { key: "l" });
    await fireEvent.keyDown(document.activeElement!, { key: "e" });
    const editor = await screen.findByRole("dialog", { name: "red_hair" });
    await fireEvent.click(
      await within(editor).findByRole("button", { name: "キャンセル" }),
    );
    await waitFor(() => expect(document.activeElement).toBe(word("red hair")));

    await fireEvent.click(
      within(browser()).getByRole("button", { name: "自分の語を作る" }),
    );
    const making = await screen.findByRole("dialog", {
      name: "自分の語を作る",
    });
    await fireEvent.input(
      within(making).getByLabelText("名前（英語のタグ名）"),
      {
        target: { value: "Sea Glass" },
      },
    );
    await fireEvent.input(within(making).getByLabelText("日本語の名前"), {
      target: { value: "シーグラス" },
    });
    await fireEvent.submit(making.querySelector("form")!);
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "自分の語を作る" })).toBe(
        null,
      ),
    );
    expect(desk.own[0]).toEqual({
      name: "sea_glass",
      values: { ja: "シーグラス", reading: null, slot: null },
    });
  });

  it("opens where it was last, in the scope it had, the hair of the appearance the first time, and switches the scope by Alt+S", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await openBrowser();
    const current = () =>
      browser().querySelector("[aria-current=true]")?.textContent;
    expect(current()).toBe("髪");
    await fireEvent.click(
      within(browser()).getByRole("button", { name: "表情" }),
    );
    expect(
      await fireEvent.keyDown(document.activeElement!, {
        key: "ß",
        code: "KeyS",
        altKey: true,
      }),
    ).toBe(false);
    expect(
      within(browser())
        .getByRole("button", { name: "辞典全体" })
        .getAttribute("aria-pressed"),
    ).toBe("true");
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();

    // again, and after a reload: where it was
    cleanup();
    panels.tags = false;
    render(App);
    await waitFor(() =>
      expect(screen.getByRole("main").dataset.state).toBe("ready"),
    );
    await screen.findByRole("combobox", { name: "モデル" });
    await fireEvent.click(
      screen.getAllByRole("button", { name: "分類から語を選ぶ" })[0],
    );
    await waitFor(() => expect(current()).toBe("表情"));
    expect(
      within(browser())
        .getByRole("button", { name: "辞典全体" })
        .getAttribute("aria-pressed"),
    ).toBe("true");
  });

  it("takes the place of the pictures while it is open, the form shown beside it, and gives the place and the keys back", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    desk.gacha(2);
    await opened(desk);
    const pictures = document.getElementById("pictures")!;
    const side = document.getElementById("side")!;
    const toggle = screen.getByRole("button", { name: "入力パネル" });
    await waitFor(() =>
      expect(pictures.querySelector("[data-cell]")).toBeTruthy(),
    );
    const cell = pictures.querySelector<HTMLElement>("[data-cell]")!;
    // from a cell, the form put away
    await fireEvent.click(toggle);
    expect(side.hidden).toBe(true);
    cell.focus();
    await fireEvent.keyDown(cell, { key: "t" });
    await waitFor(() => expect(words().length).toBeGreaterThan(0));

    expect(pictures.hidden, "the pictures give their place").toBe(true);
    expect(pictures.contains(cell), "kept as they were").toBe(true);
    expect(side.hidden, "the form the words go into is shown").toBe(false);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect((toggle as HTMLButtonElement).disabled).toBe(true);
    expect(
      screen
        .getAllByRole("tab")
        .map((tab) => (tab as HTMLButtonElement).disabled),
      "nothing to choose among while they are not shown",
    ).toEqual([true, true]);
    expect(browser().parentElement, "in the row of the desk, not over it").toBe(
      pictures.parentElement,
    );

    await fireEvent.click(
      within(browser()).getByRole("button", { name: "閉じる" }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(pictures.hidden).toBe(false);
    expect(side.hidden, "put away again, as it was").toBe(true);
    await waitFor(() =>
      expect(document.activeElement, "back to the cell that opened it").toBe(
        cell,
      ),
    );
  });

  it("gives the keys back to what opened it, and Ctrl+/ from outside puts them in it", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    const menu = screen.getByRole("link", { name: "image-desk" });
    menu.focus();
    await fireEvent.keyDown(menu, { key: "t" });
    await waitFor(() => expect(words().length).toBeGreaterThan(0));
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() =>
      expect(document.activeElement, "back to what opened it").toBe(menu),
    );

    await fireEvent.keyDown(menu, { key: "t" });
    await waitFor(() => expect(words().length).toBeGreaterThan(0));
    field().focus();
    expect(await fireEvent.keyDown(field(), { key: "/", ctrlKey: true })).toBe(
      false,
    );
    expect(screen.getByRole("dialog"), "still open").toBeTruthy();
    expect(browser().contains(document.activeElement), "the keys in it").toBe(
      true,
    );
    await fireEvent.keyDown(document.activeElement!, {
      key: "/",
      ctrlKey: true,
    });
    expect(screen.queryByRole("dialog"), "closed from inside").toBeNull();
  });

  it("takes a word out with the line it was alone on", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await write("sky\nred hair\nsmile");
    await openBrowser();
    await fireEvent.click(word("red hair"));
    expect(field().value).toBe("sky\nsmile");
  });

  it("goes back to the word whose override was kept or let go, from its editor", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    desk.own = [
      {
        name: "long_hair",
        values: { ja: "ながいかみ", reading: null, slot: null },
      },
    ];
    await opened(desk);
    await openBrowser();
    await fireEvent.keyDown(document.activeElement!, { key: "l" });
    await fireEvent.keyDown(document.activeElement!, { key: "j" });
    await fireEvent.keyDown(document.activeElement!, { key: "e" });
    const editor = await screen.findByRole("dialog", { name: "long_hair" });
    await fireEvent.click(
      await within(editor).findByRole("button", { name: "上書きを外す" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "long_hair" })).toBeNull(),
    );
    expect(desk.own).toEqual([]);
    await waitFor(() => expect(document.activeElement).toBe(word("long hair")));
  });

  it("tells, without a dictionary, where to fetch one", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await fireEvent.click(
      screen.getAllByRole("button", { name: "分類から語を選ぶ" })[0],
    );
    const panel = await screen.findByRole("dialog", {
      name: "分類から語を選ぶ",
    });
    expect(panel.textContent).toContain(
      "辞典を取得すると、分類から語を選べます。",
    );
    expect(panel.querySelector("[role=alert]")).toBeNull();
    await fireEvent.click(
      within(panel).getByRole("link", { name: "設定を開く" }),
    );
    await waitFor(() => expect(router.screen).toBe("settings"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
