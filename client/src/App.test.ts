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
import { go, router } from "./lib/router.svelte";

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

  it("keeps the header to the name, the screens used day to day and the menu, and opens on the form and the lists", async () => {
    const desk = new FakeDesk();
    vi.stubGlobal("fetch", desk.fetch);
    render(App);

    const header = screen.getByRole("banner");
    expect(header.querySelector('a[href="/"]')?.textContent).toBe("image-desk");
    expect(
      within(within(header).getByRole("navigation", { name: "主要画面" }))
        .getAllByRole("link")
        .map((link) => [link.textContent?.trim(), link.getAttribute("href")]),
    ).toEqual([
      ["ガチャ", "/"],
      ["加工", "/edit"],
      ["棚", "/shelf"],
      ["アルバム", "/album"],
      ["キャラクター", "/characters"],
      ["LoRA", "/loras"],
    ]);
    // the name, those six and the menu
    expect(header.querySelectorAll("a, button")).toHaveLength(8);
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
    expect(screen.getByRole("heading", { name: "棚" })).toBeTruthy();
    // each empty list tells what it is the list of
    expect(
      await screen.findByText(
        "棚はまだ空です。本番を描くか、絵を取り込むとここに並びます",
      ),
    ).toBeTruthy();
    expect(
      screen.getByText(
        "ガチャはまだありません。プロンプトを書いて回すと、ここに候補が並びます",
      ),
    ).toBeTruthy();
  });

  it("goes to a screen by its link beside the name, marked while that screen is shown", async () => {
    await opened(new FakeDesk());
    const nav = screen.getByRole("navigation", { name: "主要画面" });
    const marked = () =>
      within(nav)
        .getAllByRole("link")
        .filter((link) => link.getAttribute("aria-current") === "page")
        .map((link) => link.textContent?.trim());
    expect(marked()).toEqual(["ガチャ"]);

    await fireEvent.click(within(nav).getByRole("link", { name: "棚" }));
    expect(router.screen).toBe("shelf");
    expect(window.location.pathname).toBe("/shelf");
    expect(marked()).toEqual(["棚"]);

    await fireEvent.click(within(nav).getByRole("link", { name: "加工" }));
    expect(router.screen).toBe("edit");
    expect(marked()).toEqual(["加工"]);

    // a screen the menu alone leads to marks none of them
    go("settings");
    await screen.findByRole("heading", { name: "設定" });
    expect(marked()).toEqual([]);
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
    await fireEvent.click(screen.getByRole("button", { name: "回す" }));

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
    await fireEvent.click(screen.getByRole("button", { name: "回す" }));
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
    await fireEvent.click(screen.getByRole("button", { name: "回す" }));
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
      expect(finalCells().map((cell) => cell.dataset.state)).toEqual([
        "waiting",
      ]),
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
    await fireEvent.click(
      within(block).getByRole("button", { name: "取り消す" }),
    );
    await waitFor(() =>
      expect(cells().map((cell) => cell.dataset.state)).toEqual([
        "done",
        "done",
        "cancelled",
        "cancelled",
      ]),
    );
    expect(
      (
        within(block).getByRole("button", {
          name: "取り消す",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);
    expect(within(block).getByText("取り消し 2")).toBeTruthy();

    await fireEvent.click(within(block).getByRole("button", { name: "削除" }));
    const confirm = screen.getByRole("dialog");
    expect(confirm.getAttribute("aria-label")).toBe("ガチャを削除");
    expect(document.activeElement?.textContent?.trim()).toBe("キャンセル");
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "キャンセル" }),
    );
    expect(sent(`/api/gachas/${gacha.id}`, desk)).toHaveLength(0);

    await fireEvent.click(within(block).getByRole("button", { name: "削除" }));
    await fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "削除する",
      }),
    );
    await waitFor(() => expect(cells()).toHaveLength(0));
    expect(sent(`/api/gachas/${gacha.id}`, desk)[0].method).toBe("DELETE");
    expect(finalCells()).toHaveLength(1);
  });

  it("deletes a finished picture from its viewer after asking", async () => {
    const desk = new FakeDesk();
    const gacha = desk.gacha(1);
    await opened(desk);
    await fireEvent.click(cells()[0]);
    await key("f");
    await waitFor(() => expect(desk.finals).toHaveLength(1));
    desk.set(desk.finals[0].id, "done");
    await key("Escape");
    await waitFor(() => expect(finalCells()[0]?.dataset.state).toBe("done"));
    expect(finalCells()[0].querySelector("img")?.getAttribute("src")).toBe(
      `/api/finals/${desk.finals[0].id}/small`,
    );

    await fireEvent.click(finalCells()[0]);
    const dialog = screen.getByRole("dialog");
    await fireEvent.click(within(dialog).getByRole("button", { name: "削除" }));
    expect(document.activeElement?.textContent?.trim()).toBe("キャンセル");
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "削除する" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.finals).toHaveLength(0);
    await waitFor(() => expect(finalCells()).toHaveLength(0));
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

    await fireEvent.click(
      screen.getByRole("button", { name: "条件を入力欄へ戻す" }),
    );
    const prompt = screen.getByLabelText("プロンプト") as HTMLTextAreaElement;
    expect(prompt.value).toBe("a windmill in a field");
    expect(document.activeElement).toBe(prompt);
    expect(
      (screen.getByLabelText("ネガティブ") as HTMLTextAreaElement).value,
    ).toBe("blurry");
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

  it("goes back to deleting when deleting a finished picture is called off, and tells what goes", async () => {
    const desk = new FakeDesk();
    desk.gacha(2);
    await opened(desk);
    await fireEvent.click(cells()[0]);
    await key("f");
    await waitFor(() => expect(desk.finals).toHaveLength(1));
    await key("Escape");
    await waitFor(() => expect(finalCells()).toHaveLength(1));
    await fireEvent.click(finalCells()[0]);
    const dialog = screen.getByRole("dialog");
    await fireEvent.click(within(dialog).getByRole("button", { name: "削除" }));
    expect(
      within(dialog).getByText("この絵を一覧から削除します。"),
    ).toBeTruthy();
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "キャンセル" }),
    );
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("削除"),
    );
    // the finished picture drawn: its PNG goes
    desk.set(desk.finals[0].id, "done");
    await within(dialog).findByRole("button", { name: "原寸" });
    await fireEvent.click(within(dialog).getByRole("button", { name: "削除" }));
    expect(
      within(dialog).getByText("この絵の PNG を削除します。"),
    ).toBeTruthy();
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

  it("goes back to the menu button from the list of the keys opened from the menu", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
    await fireEvent.click(screen.getByRole("button", { name: "キー操作" }));
    expect(screen.getByRole("dialog").getAttribute("aria-label")).toBe(
      "キー操作",
    );
    await key("Escape");
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole("button", { name: "メニュー" }),
      ),
    );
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
    within(block).getByRole("button", { name: "取り消す" }).focus();
    await fireEvent.click(
      within(block).getByRole("button", { name: "取り消す" }),
    );
    await waitFor(() => expect(document.activeElement).toBe(cells()[0]));
  });

  it("ties what is wrong with a number to its field", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await fireEvent.input(screen.getByLabelText("枚数"), {
      target: { value: "0" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "回す" }));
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
});
