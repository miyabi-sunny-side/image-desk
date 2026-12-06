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
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { SIDE_STORAGE_KEY } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";
import { THUMBS_STORAGE_KEY } from "./lib/thumbs.svelte";
import { rail, showTab, toScreen } from "./shell";

function main(): HTMLElement {
  return screen.getByRole("main");
}

/** The page on `desk`, once it has read the lists. */
async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() => expect(main().dataset.state).toBe("ready"));
  await waitFor(() => expect(feed.state).toBe("ready"));
  await screen.findByRole("combobox", { name: "モデル" });
}

/** The cells of the candidates, in order. */
function cells(): HTMLElement[] {
  return [
    ...document.querySelectorAll<HTMLElement>(
      '[data-region="candidates"] [data-cell]',
    ),
  ];
}

function finalCells(): HTMLElement[] {
  return [
    ...document.querySelectorAll<HTMLElement>(
      '[data-region="finals"] [data-cell]',
    ),
  ];
}

function key(name: string, more: KeyboardEventInit = {}) {
  const target = document.activeElement ?? document.body;
  return fireEvent.keyDown(target, { key: name, ...more });
}

function sent(path: string, desk: FakeDesk) {
  return desk.sent.filter((one) => one.path === path);
}

describe("App", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
    form.refused = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("leads to every screen by the rail, and opens on the form and the candidates", async () => {
    const desk = new FakeDesk();
    vi.stubGlobal("fetch", desk.fetch);
    render(App);

    // each by a short word under its icon, read out by its whole name
    expect(
      within(rail())
        .getAllByRole("link")
        .map((link) => [
          link.textContent?.trim(),
          link.getAttribute("aria-label"),
          link.getAttribute("href"),
        ]),
    ).toEqual([
      ["", "image-desk", "/"],
      ["ガチャ", "ガチャ", "/"],
      ["加工", "加工", "/edit"],
      ["流れ", "型と流れ", "/templates"],
      ["棚", "棚", "/shelf"],
      ["アルバム", "アルバム", "/album"],
      ["受信箱", "受信箱", "/inbox"],
      ["キャラ", "キャラクター", "/characters"],
      ["ポーズ", "ポーズ", "/poses"],
      ["3D", "3Dモデル", "/models-3d"],
      ["LoRA", "LoRA", "/loras"],
      ["セット", "プロンプトセット", "/sets"],
      ["設定", "設定", "/settings"],
    ]);
    expect(
      rail().querySelector('a[href="/"] img')?.getAttribute("src"),
      "the mark of the page, at its head",
    ).toBe("/favicon.svg");
    // the history of the prompts and the list of the keys are opened from the settings
    expect(screen.queryByRole("button", { name: "プロンプト履歴" })).toBeNull();
    expect(screen.queryByRole("button", { name: "キー操作" })).toBeNull();
    expect(main().dataset.state).toBe("loading");

    await waitFor(() => expect(main().dataset.state).toBe("ready"));
    const picker = await screen.findByRole("combobox", { name: "モデル" });
    expect((picker as HTMLSelectElement).value).toBe("square-turbo");
    // the size the model recommends, and 25 to draw
    await waitFor(() =>
      expect(
        (screen.getByLabelText("幅") as HTMLInputElement).valueAsNumber,
      ).toBe(1024),
    );
    expect((screen.getByLabelText("枚数") as HTMLInputElement).value).toBe(
      "25",
    );
    expect((screen.getByLabelText("seed") as HTMLInputElement).value).toBe("");
    // one button of the page is filled: what draws
    expect(
      [...document.querySelectorAll(".btn.primary")].map((one) =>
        one.textContent?.trim(),
      ),
    ).toEqual(["ガチャを回す"]);
    // the candidates beside the form, the finished pictures by their tab; each empty list
    // tells what it is the list of
    expect(
      screen
        .getAllByRole("tab")
        .map((tab) => [tab.textContent, tab.getAttribute("aria-selected")]),
    ).toEqual([
      ["候補フィード", "true"],
      ["最近の棚", "false"],
    ]);
    expect(
      await screen.findByText(
        "ガチャはまだありません。プロンプトを書いて回すと、ここに候補が並びます",
      ),
    ).toBeTruthy();
    await showTab("最近の棚");
    expect(
      await screen.findByText(
        "棚はまだ空です。本番を描くか、絵を取り込むとここに並びます",
      ),
    ).toBeTruthy();
    expect(screen.queryByText(/ガチャはまだありません/)).toBeNull();
  });

  it("goes to a screen by its link in the rail, marked while that screen is shown", async () => {
    await opened(new FakeDesk());
    const marked = () =>
      within(rail())
        .getAllByRole("link")
        .filter((link) => link.getAttribute("aria-current") === "page")
        .map((link) => link.getAttribute("aria-label"));
    expect(marked()).toEqual(["ガチャ"]);

    await toScreen("棚");
    expect(router.screen).toBe("shelf");
    expect(window.location.pathname).toBe("/shelf");
    expect(marked()).toEqual(["棚"]);

    await toScreen("加工");
    expect(router.screen).toBe("edit");
    expect(marked()).toEqual(["加工"]);

    await toScreen("設定");
    await screen.findByRole("heading", { name: "設定" });
    expect(marked()).toEqual(["設定"]);

    // the mark of the page leads home
    await fireEvent.click(
      within(rail()).getByRole("link", { name: "image-desk" }),
    );
    expect(router.screen).toBe("gacha");
  });

  it("puts the form away and shows it again by the button of the bar, kept for the next visit, and shows it for what is written into it", async () => {
    const desk = new FakeDesk();
    desk.gacha(2, 2, "a windmill in a field");
    await opened(desk);
    const toggle = screen.getByRole("button", { name: "入力パネル" });
    const side = document.getElementById("side")!;
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect(toggle.getAttribute("aria-controls")).toBe("side");
    expect(side.hidden).toBe(false);

    await fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(side.hidden, "put away, with what is filled in").toBe(true);
    expect(screen.queryByRole("button", { name: "ガチャを回す" })).toBeNull();
    expect(window.localStorage.getItem(SIDE_STORAGE_KEY)).toBe("closed");
    // the candidates stay, and their keys
    expect(cells()).toHaveLength(2);

    // i puts the keys in the prompt, the form shown for it
    cells()[0].focus();
    await key("i");
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByLabelText("プロンプト")),
    );
    expect(side.hidden).toBe(false);
    expect(window.localStorage.getItem(SIDE_STORAGE_KEY)).toBeNull();

    // the conditions of a gacha go back into a form that is shown
    await fireEvent.click(toggle);
    await fireEvent.click(screen.getByRole("button", { name: "条件を戻す" }));
    await waitFor(() => expect(side.hidden).toBe(false));
    expect(
      (screen.getByLabelText("プロンプト") as HTMLTextAreaElement).value,
    ).toBe("a windmill in a field");
  });

  it("shows the pictures of the tab chosen, by a press and by the arrows, and the candidates once a gacha is drawn", async () => {
    const desk = new FakeDesk();
    desk.gacha(2);
    await opened(desk);
    const tab = (name: string) => screen.getByRole("tab", { name });
    const panel = screen.getByRole("tabpanel");
    expect(panel.getAttribute("aria-labelledby")).toBe(tab("候補フィード").id);
    expect(cells()).toHaveLength(2);

    // the arrows of the tabs choose among them, and are not the cells' to move by
    tab("候補フィード").focus();
    expect(await key("ArrowRight"), "kept from the page").toBe(false);
    expect(document.activeElement).toBe(tab("最近の棚"));
    expect(tab("最近の棚").getAttribute("aria-selected")).toBe("true");
    expect(tab("候補フィード").tabIndex, "one stop of Tab for the two").toBe(
      -1,
    );
    expect(panel.getAttribute("aria-labelledby")).toBe(tab("最近の棚").id);
    expect(cells(), "one list at a time").toHaveLength(0);
    expect(
      document.querySelector('[data-region="finals"]'),
      "the finished pictures in its place",
    ).toBeTruthy();

    // a gacha drawn from here is shown: its candidates take the place of the shelf
    form.draft.positive = "a quiet street";
    await fireEvent.click(screen.getByRole("button", { name: "ガチャを回す" }));
    await waitFor(() => expect(cells()).toHaveLength(27));
    expect(tab("候補フィード").getAttribute("aria-selected")).toBe("true");
  });

  it("shows the pictures as large as is chosen, kept for the next visit", async () => {
    await opened(new FakeDesk());
    const frame = document.querySelector<HTMLElement>("[data-thumbs]")!;
    const sizes = screen.getByRole("radiogroup", { name: "絵の大きさ" });
    const size = (name: string) => within(sizes).getByRole("radio", { name });
    expect(frame.dataset.thumbs).toBe("m");
    expect(size("M").getAttribute("aria-checked")).toBe("true");

    await fireEvent.click(size("L"));
    expect(frame.dataset.thumbs).toBe("l");
    expect(size("L").getAttribute("aria-checked")).toBe("true");
    expect(size("M").getAttribute("aria-checked")).toBe("false");
    expect(window.localStorage.getItem(THUMBS_STORAGE_KEY)).toBe("l");

    size("L").focus();
    await key("Home");
    expect(frame.dataset.thumbs).toBe("s");
    expect(document.activeElement).toBe(size("S"));
  });

  it("takes a size of each shape at the pixels the model recommends, marking the shape the size is of", async () => {
    await opened(new FakeDesk());
    const shape = (name: string) => screen.getByRole("button", { name });
    const size = () =>
      ["幅", "高さ"].map(
        (label) => (screen.getByLabelText(label) as HTMLInputElement).value,
      );
    await waitFor(() => expect(size()).toEqual(["1024", "1024"]));
    expect(shape("正方形 1:1").getAttribute("aria-pressed")).toBe("true");

    await fireEvent.click(shape("縦長 2:3"));
    expect(size()).toEqual(["832", "1216"]);
    expect(shape("縦長 2:3").getAttribute("aria-pressed")).toBe("true");
    expect(shape("正方形 1:1").getAttribute("aria-pressed")).toBe("false");

    // turned on its side, it is the shape that lies
    await fireEvent.click(
      screen.getByRole("button", { name: "縦横を入れ替える" }),
    );
    expect(shape("横長 3:2").getAttribute("aria-pressed")).toBe("true");
    await fireEvent.click(shape("16:9"));
    expect(size()).toEqual(["1344", "768"]);

    // a size of one's own is of none of them
    await fireEvent.input(screen.getByLabelText("幅"), {
      target: { value: "1000" },
    });
    expect(
      ["縦長 2:3", "正方形 1:1", "横長 3:2", "16:9"].map((name) =>
        shape(name).getAttribute("aria-pressed"),
      ),
    ).toEqual(["false", "false", "false", "false"]);
  });

  it("tells a desk that does not answer and asks it again on retry", async () => {
    const desk = new FakeDesk();
    desk.infoDown = true;
    vi.stubGlobal("fetch", desk.fetch);
    render(App);

    expect(await screen.findByText("読み込みに失敗しました")).toBeTruthy();
    expect(main().dataset.state).toBe("error");

    desk.infoDown = false;
    await fireEvent.click(screen.getByRole("button", { name: "再試行" }));
    await waitFor(() => expect(main().dataset.state).toBe("ready"));
  });

  it("draws a gacha of what is filled in, and its cells fill in as they are drawn", async () => {
    const desk = new FakeDesk();
    await opened(desk);

    const prompt = screen.getByLabelText("プロンプト");
    await fireEvent.input(prompt, { target: { value: "a red bicycle" } });
    await fireEvent.click(
      screen.getByRole("button", { name: "縦横を入れ替える" }),
    );
    await fireEvent.change(screen.getByRole("combobox", { name: "モデル" }), {
      target: { value: "tall-xl" },
    });
    // a model chosen brings the size it recommends; it can be turned on its side
    await waitFor(() =>
      expect(
        (screen.getByLabelText("高さ") as HTMLInputElement).valueAsNumber,
      ).toBe(1344),
    );
    await fireEvent.click(
      screen.getByRole("button", { name: "縦横を入れ替える" }),
    );
    await fireEvent.click(screen.getByRole("button", { name: "ガチャを回す" }));

    await waitFor(() => expect(cells()).toHaveLength(25));
    expect(sent("/api/gachas", desk)[0].body).toEqual({
      model: "tall-xl",
      positive: "a red bicycle",
      negative: "",
      width: 1344,
      height: 1024,
      count: 25,
    });
    expect(cells().every((cell) => cell.dataset.state === "waiting")).toBe(
      true,
    );
    expect(cells()[0].querySelector("img")).toBeNull();

    const gacha = desk.gachas[0];
    desk.set(gacha.candidates[0].id, "done");
    desk.set(gacha.candidates[1].id, "running");
    await waitFor(() => expect(cells()[0].querySelector("img")).toBeTruthy());
    expect(cells()[0].querySelector("img")?.getAttribute("src")).toBe(
      `/api/candidates/${gacha.candidates[0].id}/picture`,
    );
    expect(cells()[1].dataset.state).toBe("running");
    expect(cells()[0].getAttribute("aria-label")).toBe("1/25 seed 1000 完成");
    expect(screen.getByText("1/25")).toBeTruthy();
  });

  it("tells in words what cannot be drawn, and what the desk refused", async () => {
    const desk = new FakeDesk();
    await opened(desk);

    await fireEvent.input(screen.getByLabelText("枚数"), {
      target: { value: "0" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "ガチャを回す" }));
    expect(screen.getByText("プロンプトを入力してください")).toBeTruthy();
    expect(screen.getByText("枚数は 1〜100 にしてください")).toBeTruthy();
    expect(
      screen.getByLabelText("プロンプト").getAttribute("aria-invalid"),
    ).toBe("true");
    expect(sent("/api/gachas", desk)).toHaveLength(0);

    desk.refuse = "model: ComfyUI does not have vae/x.safetensors";
    await fireEvent.input(screen.getByLabelText("プロンプト"), {
      target: { value: "a cat" },
    });
    await fireEvent.input(screen.getByLabelText("枚数"), {
      target: { value: "3" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "ガチャを回す" }));
    expect(
      await screen.findByText(
        "投入できませんでした: model: ComfyUI does not have vae/x.safetensors",
      ),
    ).toBeTruthy();
  });

  it("opens a candidate, goes on with the keys, and has its finished picture drawn and opened", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(3);
    await opened(desk);
    const [first, second] = gacha.candidates;

    await fireEvent.click(cells()[0]);
    let dialog = screen.getByRole("dialog");
    expect(dialog.getAttribute("aria-label")).toBe("候補 1/3");
    expect(within(dialog).getByText("1000")).toBeTruthy();
    expect(within(dialog).getByText("a lighthouse")).toBeTruthy();
    expect(within(dialog).getByRole("img").getAttribute("src")).toBe(
      `/api/candidates/${first.id}/picture`,
    );

    await key("l");
    dialog = screen.getByRole("dialog");
    expect(dialog.getAttribute("aria-label")).toBe("候補 2/3");
    await key("f");
    await waitFor(() => expect(sent("/api/finals", desk)).toHaveLength(1));
    expect(sent("/api/finals", desk)[0].body).toEqual({ candidate: second.id });
    expect(await within(dialog).findByText("本番 待機中")).toBeTruthy();
    // the cell tells it too
    expect(cells()[1].getAttribute("aria-label")).toBe(
      "2/3 seed 1001 完成、本番 待機中",
    );
    await key("f");
    expect(sent("/api/finals", desk)).toHaveLength(1);

    desk.set(desk.finals[0].id, "done");
    const open = await within(dialog).findByRole("button", {
      name: "本番を開く",
    });
    const save = within(dialog).getByRole("link", { name: "保存" });
    expect(save.getAttribute("href")).toBe(
      `/api/finals/${desk.finals[0].id}/picture`,
    );
    expect(save.getAttribute("download")).toBe(
      `image-desk-${desk.finals[0].id}.png`,
    );
    await fireEvent.click(open);
    dialog = screen.getByRole("dialog");
    expect(dialog.getAttribute("aria-label")).toBe("本番 1/1");
    const whole = within(dialog).getByRole("button", { name: "原寸" });
    expect(whole.getAttribute("aria-pressed")).toBe("false");
    await fireEvent.click(whole);
    expect(whole.getAttribute("aria-pressed")).toBe("true");

    await key("Escape");
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(cells()[1]));
  });

  it("moves among the cells by the keys and acts on the one in focus", async () => {
    const desk = new FakeDesk();
    const older = desk.gacha(2, 2, "an old harbour");
    const newer = desk.gacha(3, 2);
    await opened(desk);
    // one cell of the list is in the order of Tab
    expect(cells().filter((cell) => cell.tabIndex === 0)).toHaveLength(1);

    await key("j");
    expect(document.activeElement).toBe(cells()[0]);
    await key("l");
    await key("l");
    expect(document.activeElement).toBe(cells()[2]);
    await key("l");
    expect(document.activeElement, "on into the gacha before").toBe(cells()[3]);
    expect(cells()[3].dataset.id).toBe(String(older.candidates[0].id));
    await key("ArrowLeft");
    expect(document.activeElement).toBe(cells()[2]);
    expect(cells().filter((cell) => cell.tabIndex === 0)).toEqual([cells()[2]]);

    // f on a candidate still to be drawn does nothing; on one drawn, asks for it
    await key("f");
    expect(sent("/api/finals", desk)).toHaveLength(0);
    await key("h");
    await key("f");
    await waitFor(() => expect(sent("/api/finals", desk)).toHaveLength(1));
    expect(sent("/api/finals", desk)[0].body).toEqual({
      candidate: newer.candidates[1].id,
    });
    await waitFor(() =>
      expect(cells()[1].getAttribute("aria-label")).toBe(
        "2/3 seed 1001 完成、本番 待機中",
      ),
    );

    // Enter opens it; i puts the keys in the prompt and Escape takes them back
    await fireEvent.click(document.activeElement as HTMLElement);
    expect(screen.getByRole("dialog").getAttribute("aria-label")).toBe(
      "候補 2/3",
    );
    await key("Escape");
    await key("i");
    expect(document.activeElement).toBe(screen.getByLabelText("プロンプト"));
    await key("Escape");
    await waitFor(() => expect(document.activeElement).toBe(cells()[1]));

    // Ctrl+Enter in a field draws
    form.draft.positive = "a quiet street";
    screen.getByLabelText("プロンプト").focus();
    await key("Enter", { ctrlKey: true });
    await waitFor(() => expect(sent("/api/gachas", desk)).toHaveLength(1));

    await key("Escape");
    await key("?");
    const help = screen.getByRole("dialog");
    expect(help.getAttribute("aria-label")).toBe("キー操作");
    expect(
      within(help).getAllByText("本番出力を頼む・できた本番を開く"),
    ).toHaveLength(2);
  });

  it("cancels a gacha, and deletes it after asking, leaving its finished pictures", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(4, 2);
    await opened(desk);
    await fireEvent.click(cells()[0]);
    await fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "本番出力",
      }),
    );
    await waitFor(() => expect(desk.finals).toHaveLength(1));
    await key("Escape");

    const block = document.querySelector<HTMLElement>(
      `[data-gacha="${gacha.id}"]`,
    )!;
    // while it is drawn, its one place holds what stops it
    const more = () =>
      within(block).queryByRole("button", { name: "その他の操作" });
    expect(more()).toBeNull();
    await fireEvent.click(within(block).getByRole("button", { name: "中止" }));
    await waitFor(() =>
      expect(cells().map((cell) => cell.dataset.state)).toEqual([
        "done",
        "done",
        "cancelled",
        "cancelled",
      ]),
    );
    // once nothing is left to stop, what is done with it: no button that cannot be pressed
    expect(within(block).queryByRole("button", { name: "中止" })).toBeNull();
    expect(block.querySelectorAll("button:disabled")).toHaveLength(0);
    expect(within(block).getByText("取り消し 2")).toBeTruthy();

    const remove = async () => {
      await fireEvent.click(more()!);
      await fireEvent.click(
        within(block).getByRole("button", { name: "削除" }),
      );
    };
    await remove();
    const confirm = screen.getByRole("dialog");
    expect(confirm.getAttribute("aria-label")).toBe("ガチャを削除");
    expect(document.activeElement?.textContent?.trim()).toBe("キャンセル");
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "キャンセル" }),
    );
    expect(sent(`/api/gachas/${gacha.id}`, desk)).toHaveLength(0);
    await waitFor(() =>
      expect(document.activeElement, "back to what asked").toBe(more()),
    );

    await remove();
    await fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "削除する",
      }),
    );
    await waitFor(() => expect(cells()).toHaveLength(0));
    expect(sent(`/api/gachas/${gacha.id}`, desk)[0].method).toBe("DELETE");
    await showTab("最近の棚");
    expect(finalCells()).toHaveLength(1);
  });

  it("deletes finished pictures consecutively from the viewer without confirmation and without crashing ResizeObserver", async () => {
    class StrictResizeObserver {
      observe(target: Element) {
        if (!(target instanceof Element)) {
          throw new TypeError(
            "Failed to execute 'observe' on 'ResizeObserver': parameter 1 is not of type 'Element'.",
          );
        }
      }
      unobserve() {}
      disconnect() {}
    }
    vi.stubGlobal("ResizeObserver", StrictResizeObserver);

    const desk = new FakeDesk();
    const gacha = desk.gacha(1);
    const extra1 = desk.shelved("gacha");
    const extra2 = desk.shelved("gacha");
    await opened(desk);
    await fireEvent.click(cells()[0]);
    await key("f");
    await waitFor(() => expect(desk.finals).toHaveLength(3));
    const fromGacha = desk.finals[0];
    desk.set(fromGacha.id, "done");
    await key("Escape");
    await showTab("最近の棚");
    await waitFor(() => expect(finalCells()).toHaveLength(3));
    await waitFor(() => expect(finalCells()[0]?.dataset.state).toBe("done"));
    expect(finalCells()[0].querySelector("img")?.getAttribute("src")).toBe(
      `/api/finals/${fromGacha.id}/small`,
    );

    const fetchCallsBefore = desk.fetch.mock.calls.length;

    // 1st delete in viewer: immediate, no confirmation prompt
    await fireEvent.click(finalCells()[0]);
    const dialog1 = screen.getByRole("dialog");
    await fireEvent.click(
      within(dialog1).getByRole("button", { name: "削除" }),
    );
    expect(
      within(dialog1).queryByRole("button", { name: "削除する" }),
    ).toBeNull();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.finals.map((one) => one.id)).toEqual([extra2.id, extra1.id]);
    await waitFor(() => expect(finalCells()).toHaveLength(2));
    // Must not send a spurious GET /api/finals/{deletedId} after self-deletion
    const getsAfterFirst = desk.fetch.mock.calls
      .slice(fetchCallsBefore)
      .map(([url, init]) => `${init?.method ?? "GET"} ${String(url)}`);
    expect(getsAfterFirst).not.toContain(`GET /api/finals/${fromGacha.id}`);

    // Focus returns to a remaining shelf cell and the next picture can be opened & deleted immediately
    await waitFor(() =>
      expect(
        (document.activeElement as HTMLElement)?.closest(
          '[data-region="finals"]',
        ),
      ).not.toBeNull(),
    );
    await fireEvent.click(finalCells()[0]);
    const dialog2 = await screen.findByRole("dialog");
    await fireEvent.click(
      within(dialog2).getByRole("button", { name: "削除" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(finalCells()).toHaveLength(1));
    expect(desk.finals.map((one) => one.id)).toEqual([extra1.id]);

    // Deleting the last picture leaves the shelf empty and restores focus without errors
    await fireEvent.click(finalCells()[0]);
    const dialog3 = await screen.findByRole("dialog");
    await fireEvent.click(
      within(dialog3).getByRole("button", { name: "削除" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(finalCells()).toHaveLength(0));

    await showTab("候補フィード");
    await waitFor(() =>
      expect(cells()[0].getAttribute("aria-label")).toBe("1/1 seed 1000 完成"),
    );
    expect(gacha.candidates[0].final).toBeNull();
  });

  it("puts the conditions of a gacha back in the form to draw again", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(12, 12, "a windmill in a field");
    gacha.recipe.settings.width = 832;
    gacha.recipe.settings.height = 1216;
    await opened(desk);
    form.draft.seed = 5;

    await fireEvent.click(screen.getByRole("button", { name: "条件を戻す" }));
    const prompt = screen.getByLabelText("プロンプト") as HTMLTextAreaElement;
    expect(prompt.value).toBe("a windmill in a field");
    expect(document.activeElement).toBe(prompt);
    // the negative is folded away until it is asked for, and tells that it holds something
    const negative = document.getElementById("negative") as HTMLTextAreaElement;
    expect(negative.value).toBe("blurry");
    const fold = negative.closest("details")!;
    expect(fold.open).toBe(false);
    expect(fold.querySelector("summary")?.textContent).toContain("入力あり");
    const number = (label: string) =>
      (screen.getByLabelText(label) as HTMLInputElement).value;
    expect([
      number("幅"),
      number("高さ"),
      number("枚数"),
      number("seed"),
    ]).toEqual(["832", "1216", "12", ""]);
  });

  it("keeps a failed candidate with its reason, and tells a ComfyUI it cannot reach", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(2, 1);
    gacha.candidates[1].state = "failed";
    gacha.candidates[1].error = "CUDA out of memory";
    desk.comfyuiError = "error sending request: Connection refused";
    await opened(desk);

    expect(cells()[1].dataset.state).toBe("failed");
    expect(within(cells()[1]).getByText("CUDA out of memory")).toBeTruthy();
    expect(cells()[1].getAttribute("aria-label")).toBe(
      "2/2 seed 1001 失敗: CUDA out of memory",
    );
    expect(screen.getByText("失敗 1")).toBeTruthy();
    expect(
      screen.getByText("ComfyUI に届かないため、生成を待っています"),
    ).toBeTruthy();
    expect(
      screen.getByText("error sending request: Connection refused"),
    ).toBeTruthy();

    desk.comfyuiError = null;
    desk.bump();
    await waitFor(() =>
      expect(
        screen.queryByText("ComfyUI に届かないため、生成を待っています"),
      ).toBeNull(),
    );
  });

  it("keeps the keys on a control in a viewer when what held them goes", async () => {
    const desk = new FakeDesk();
    desk.gacha(3);
    await opened(desk);
    await fireEvent.click(cells()[0]);
    const dialog = () => screen.getByRole("dialog");
    // the keys begin on asking for the finished picture
    expect(document.activeElement?.textContent?.trim()).toBe("本番出力");
    // moving: on the way it went
    await key("l");
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe(
        "次の候補",
      ),
    );
    await key("l");
    await waitFor(() =>
      expect(
        document.activeElement?.getAttribute("aria-label"),
        "the last: back the other way",
      ).toBe("前の候補"),
    );
    await key("h");
    // asked for: on to the next candidate
    await key("f");
    await waitFor(() => expect(desk.finals).toHaveLength(1));
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe(
        "次の候補",
      ),
    );
    // cancelled: back on asking for it
    await fireEvent.click(
      await within(dialog()).findByRole("button", { name: "本番を取り消す" }),
    );
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("本番出力"),
    );
    expect(dialog().contains(document.activeElement)).toBe(true);
  });

  it("keeps the keys in a dialog: Tab from what went away goes back into it", async () => {
    const desk = new FakeDesk();
    desk.gacha(1);
    await opened(desk);
    await fireEvent.click(cells()[0]);
    (document.activeElement as HTMLElement).blur();
    expect(document.activeElement).toBe(document.body);
    await fireEvent.keyDown(document.body, { key: "Tab" });
    expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(
      true,
    );
    await fireEvent.keyDown(document.body, { key: "Tab", shiftKey: true });
    expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(
      true,
    );
  });

  it("prevents duplicate delete requests in flight, keeps 409-protected pictures with reason, and deletes another picture cleanly on /shelf", async () => {
    class StrictResizeObserver {
      observe(target: Element) {
        if (!(target instanceof Element)) {
          throw new TypeError(
            "Failed to execute 'observe' on 'ResizeObserver': parameter 1 is not of type 'Element'.",
          );
        }
      }
      unobserve() {}
      disconnect() {}
    }
    vi.stubGlobal("ResizeObserver", StrictResizeObserver);

    const desk = new FakeDesk();
    const kept = desk.shelved("gacha");
    const waiting = desk.shelved("edit", { state: "waiting" });
    const removable = desk.shelved("gacha");
    desk.album.push({ id: kept.id, added: 1, labels: [] });
    await opened(desk);
    await toScreen("棚");
    await screen.findByRole("heading", { name: "棚" });
    await waitFor(() => expect(finalCells()).toHaveLength(3));

    // Protected picture returns 409 immediately, shows reason, and keeps focus on delete
    await fireEvent.click(
      document.querySelector<HTMLElement>(
        `[data-region="finals"] [data-cell][data-id="${kept.id}"]`,
      )!,
    );
    const dialog = await screen.findByRole("dialog");
    await fireEvent.click(within(dialog).getByRole("button", { name: "削除" }));
    expect((await within(dialog).findByRole("alert")).textContent).toContain(
      `消せません: picture ${kept.id} cannot be deleted while it is in the album`,
    );
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe("削除"),
    );
    expect(desk.finals.some((one) => one.id === kept.id)).toBe(true);

    // Move to the waiting picture inside the same viewer: error clears, delete is guarded while in flight
    await key("h");
    await waitFor(() => expect(within(dialog).queryByRole("alert")).toBeNull());
    const release = desk.hold(`delete-final:${waiting.id}`);
    const delBtn = within(dialog).getByRole("button", {
      name: "削除",
    }) as HTMLButtonElement;
    await fireEvent.click(delBtn);
    await waitFor(() => expect(delBtn.disabled).toBe(true));
    await fireEvent.click(delBtn);
    expect(
      desk.sent.filter(
        (one) =>
          one.method === "DELETE" && one.path === `/api/finals/${waiting.id}`,
      ),
    ).toHaveLength(1);
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(finalCells()).toHaveLength(2));

    // Next picture on /shelf opens and deletes cleanly right after
    await fireEvent.click(
      document.querySelector<HTMLElement>(
        `[data-region="finals"] [data-cell][data-id="${removable.id}"]`,
      )!,
    );
    const dialog2 = await screen.findByRole("dialog");
    await fireEvent.click(
      within(dialog2).getByRole("button", { name: "削除" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(finalCells()).toHaveLength(1));
    expect(desk.finals.map((one) => one.id)).toEqual([kept.id]);
  });

  it("goes to the finished picture before and after in its viewer, by the keys and the buttons", async () => {
    const desk = new FakeDesk();
    desk.gacha(3);
    await opened(desk);
    for (const at of [0, 1, 2]) {
      cells()[at].focus();
      await key("f");
      await waitFor(() => expect(desk.finals).toHaveLength(at + 1));
    }
    await showTab("最近の棚");
    await waitFor(() => expect(finalCells()).toHaveLength(3));
    await fireEvent.click(finalCells()[0]);
    const title = () => screen.getByRole("dialog").getAttribute("aria-label");
    expect(title()).toBe("本番 1/3");
    expect(screen.getAllByText(String(desk.finals[0].seed))).toHaveLength(1);
    await key("l");
    expect(title()).toBe("本番 2/3");
    await key("j");
    expect(title()).toBe("本番 3/3");
    await key("l");
    expect(title(), "it stays at the end").toBe("本番 3/3");
    await fireEvent.click(screen.getByRole("button", { name: "前の絵" }));
    expect(title()).toBe("本番 2/3");
    await key("Escape");
    await waitFor(() => expect(document.activeElement).toBe(finalCells()[1]));
  });

  it("opens the list of the keys over a viewer, and goes back into it", async () => {
    const desk = new FakeDesk();
    desk.gacha(2);
    await opened(desk);
    await fireEvent.click(cells()[0]);
    const before = document.activeElement;
    await key("?");
    const dialogs = screen.getAllByRole("dialog");
    expect(dialogs.map((d) => d.getAttribute("aria-label"))).toEqual([
      "候補 1/2",
      "キー操作",
    ]);
    await key("Escape");
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    await waitFor(() => expect(document.activeElement).toBe(before));
  });

  it("opens the list of the keys from the settings with all major groups, and goes back to its button there", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await toScreen("設定");
    const button = await screen.findByRole("button", { name: "キー操作" });
    button.focus();
    await fireEvent.click(button);
    const dialog = screen.getByRole("dialog");
    expect(dialog.getAttribute("aria-label")).toBe("キー操作");
    const headings = [...dialog.querySelectorAll("h3")].map(
      (h) => h.textContent,
    );
    expect(headings).toEqual(
      expect.arrayContaining([
        "一覧",
        "拡大中",
        "入力",
        "補完の候補",
        "描き直し",
        "アルバム",
        "履歴",
        "語を探す",
        "全般",
      ]),
    );
    await key("Escape");
    await waitFor(() => expect(document.activeElement).toBe(button));
  });

  it("does not press a button again, nor send the form again, by a held Enter", async () => {
    const desk = new FakeDesk();
    desk.gacha(1);
    await opened(desk);
    const held = async (target: Element) =>
      !(await fireEvent.keyDown(target, { key: "Enter", repeat: true }));
    expect(await held(cells()[0]), "a cell").toBe(true);
    expect(
      await held(screen.getByRole("button", { name: "縦横を入れ替える" })),
      "a button",
    ).toBe(true);
    expect(
      await held(screen.getByLabelText("枚数")),
      "a field of the form",
    ).toBe(true);
    expect(await held(screen.getByLabelText("プロンプト")), "a text").toBe(
      false,
    );
    expect(
      !(await fireEvent.keyDown(cells()[0], { key: "Enter" })),
      "a first Enter",
    ).toBe(false);
  });

  it("puts the keys on the gacha just drawn, and on its first cell once it is cancelled", async () => {
    const desk = new FakeDesk();
    desk.gacha(2);
    await opened(desk);
    cells()[1].focus();
    form.draft.positive = "a quiet street";
    screen.getByLabelText("プロンプト").focus();
    await key("Enter", { ctrlKey: true });
    await waitFor(() => expect(cells()).toHaveLength(27));
    await key("Escape");
    await waitFor(() => expect(document.activeElement).toBe(cells()[0]));
    const gacha = desk.gachas[0];
    expect(cells()[0].dataset.id).toBe(String(gacha.candidates[0].id));

    const block = document.querySelector<HTMLElement>(
      `[data-gacha="${gacha.id}"]`,
    )!;
    within(block).getByRole("button", { name: "中止" }).focus();
    await fireEvent.click(within(block).getByRole("button", { name: "中止" }));
    await waitFor(() => expect(document.activeElement).toBe(cells()[0]));
  });

  it("ties what is wrong with a number to its field", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await fireEvent.input(screen.getByLabelText("枚数"), {
      target: { value: "0" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "ガチャを回す" }));
    const count = screen.getByLabelText("枚数");
    const told = document.getElementById(
      count.getAttribute("aria-describedby") ?? "",
    );
    expect(told?.textContent).toBe("枚数は 1〜100 にしてください");
  });

  it("keeps Ctrl+K from the browser's search bar wherever the keys are, under a Caps Lock too", async () => {
    await opened(new FakeDesk());
    const stopped = async (where: string) => {
      for (const name of ["k", "K"]) {
        expect(
          await key(name, { ctrlKey: true }),
          `${where}: Ctrl+${name}`,
        ).toBe(false);
      }
    };
    // on the gachas: the keys on the page, and in the prompt with no list open
    await stopped("the gachas");
    screen.getByLabelText("プロンプト").focus();
    await stopped("the prompt");
    // with another modifier the key is the browser's, and an IME that composes keeps it
    for (const more of [
      { shiftKey: true },
      { altKey: true },
      { metaKey: true },
      { isComposing: true },
      { keyCode: 229 },
    ]) {
      expect(
        await key("k", { ctrlKey: true, ...more }),
        JSON.stringify(more),
      ).toBe(true);
    }
    // in the history that holds nothing, where Ctrl+J has nothing to move to either
    await key("r", { ctrlKey: true });
    await screen.findByText(/履歴はまだありません/);
    screen.getByRole("combobox", { name: "履歴を絞り込む" }).focus();
    await stopped("the empty history");
    for (const name of ["j", "J"]) {
      expect(
        await key(name, { ctrlKey: true }),
        `the empty history: Ctrl+${name}`,
      ).toBe(false);
    }
    await key("Escape");
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "プロンプト履歴" }),
      ).toBeNull(),
    );
    // on a screen that is no desk
    go("settings");
    await screen.findByRole("heading", { name: "設定" });
    await stopped("the settings");
  });

  it("opens turnaround settings in the shared Modal, closes on Escape/cancel, and submits options", async () => {
    const desk = new FakeDesk();
    desk.tools.push(
      {
        id: "minimini-h3-turnaround",
        kind: "minimini-h3-turnaround",
        does: "turnaround",
        name: "MiniMini-H3 360",
        available: true,
        missing: [],
        nodes: true,
      },
      {
        id: "vggt-geometry",
        kind: "vggt-geometry",
        does: "vggt",
        name: "VGGT",
        available: true,
        missing: [],
        nodes: true,
      },
    );
    const pic = desk.shelved("gacha");
    await opened(desk);
    await showTab("最近の棚");
    await waitFor(() => expect(finalCells()).toHaveLength(1));

    const openTurnaround = async () => {
      await fireEvent.contextMenu(finalCells()[0], {
        clientX: 40,
        clientY: 40,
      });
      const item = await screen.findByRole("menuitem", {
        name: "360 度ターンアラウンドを作成",
      });
      await fireEvent.click(item);
      return await screen.findByRole("dialog", {
        name: "360度ターンアラウンドの設定",
      });
    };

    // Opens as a real Modal (aria-modal="true") and closes on Escape
    let dialog = await openTurnaround();
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(dialog.querySelector(".btn.small")).toBeNull();
    expect(dialog.querySelector(".modal-foot .btn.primary")).toBeTruthy();
    await key("Escape");
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "360度ターンアラウンドの設定" }),
      ).toBeNull(),
    );

    // Reopens and closes on Cancel
    dialog = await openTurnaround();
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "キャンセル" }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "360度ターンアラウンドの設定" }),
      ).toBeNull(),
    );

    // Reopens, configures frame_count / cutout / run_vggt, and submits
    dialog = await openTurnaround();
    const frames = within(dialog).getByLabelText("切り出しフレーム数（8〜16）");
    await fireEvent.input(frames, { target: { value: "16" } });
    await fireEvent.click(
      within(dialog).getByLabelText(/BEN3 で事前に背景を切り抜く/),
    );
    await fireEvent.click(
      within(dialog).getByLabelText(/完了後に VGGT カメラ推定を自動実行する/),
    );
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "作成を開始" }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "360度ターンアラウンドの設定" }),
      ).toBeNull(),
    );
    expect(sent("/api/turnarounds", desk)).toEqual([
      {
        method: "POST",
        path: "/api/turnarounds",
        body: {
          picture: pic.id,
          frame_count: 16,
          cutout: true,
          run_vggt: true,
        },
      },
    ]);
  });

  it("handles Esc from form and cell entry across recent shelf, edit, /shelf, /album, and blocks 'a' on unfinished pictures", async () => {
    const desk = new FakeDesk();
    const donePic = desk.shelved("gacha");
    const waitingPic = desk.shelved("edit", { state: "waiting" });
    desk.album.push({ id: donePic.id, added: 1, labels: [] });
    await opened(desk);

    // Recent shelf tab on gacha desk: Esc from prompt focuses a final cell, and 'a' ignores waiting cell
    await showTab("最近の棚");
    await waitFor(() => expect(finalCells()).toHaveLength(2));
    const prompt = screen.getByLabelText("プロンプト");
    prompt.focus();
    await key("Escape");
    await waitFor(() =>
      expect(
        (document.activeElement as HTMLElement)?.closest(
          "[data-region=finals]",
        ),
      ).not.toBeNull(),
    );

    const waitingCell = document.querySelector<HTMLElement>(
      `[data-region="finals"] [data-cell][data-id="${waitingPic.id}"]`,
    )!;
    waitingCell.focus();
    await fireEvent.keyDown(waitingCell, { key: "a" });
    expect(screen.getByRole("main").dataset.screen).toBe("gacha");

    // Edit screen: Esc from instruction focuses a final cell
    await toScreen("加工");
    const instruction = await screen.findByLabelText("指示");
    instruction.focus();
    await key("Escape");
    await waitFor(() =>
      expect(
        (document.activeElement as HTMLElement)?.closest(
          "[data-region=finals]",
        ),
      ).not.toBeNull(),
    );

    // /shelf: arrow key from heading enters the shelf grid
    await toScreen("棚");
    const shelfHeading = await screen.findByRole("heading", { name: "棚" });
    shelfHeading.focus();
    await key("j");
    await waitFor(() =>
      expect(
        (document.activeElement as HTMLElement)?.closest(
          "[data-region=finals]",
        ),
      ).not.toBeNull(),
    );

    // /album: arrow key from heading enters the album grid
    await toScreen("アルバム");
    const albumHeading = await screen.findByRole("heading", {
      name: "アルバム",
    });
    albumHeading.focus();
    await key("j");
    await waitFor(() =>
      expect(
        (document.activeElement as HTMLElement)?.closest("[data-region=album]"),
      ).not.toBeNull(),
    );
  });

  it("disables inpaint in FinalViewer use menu when ComfyUI lacks inpaint nodes", async () => {
    const desk = new FakeDesk();
    desk.inpaint = false;
    const pic = desk.shelved("gacha");
    await opened(desk);
    await showTab("最近の棚");
    await waitFor(() => expect(finalCells()).toHaveLength(1));
    await fireEvent.click(finalCells()[0]);
    const dialog = await screen.findByRole("dialog", { name: /^本番/ });
    await fireEvent.click(within(dialog).getByRole("button", { name: "使う" }));
    const inpaintBtn = await within(dialog).findByRole("button", {
      name: /一部を描き直す/,
    });
    expect(inpaintBtn.getAttribute("aria-disabled")).toBe("true");
    expect(inpaintBtn.textContent).toContain(
      "ComfyUIに描き直しのノードがありません",
    );
    void pic;
  });
});
