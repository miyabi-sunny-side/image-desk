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
import { models } from "./lib/models.svelte";
import { panels } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";
import { toScreen } from "./shell";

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

async function write(text: string, label = "プロンプト") {
  const area = field(label);
  area.focus();
  area.value = text;
  area.setSelectionRange(text.length, text.length);
  await fireEvent.input(area, { inputType: "insertFromPaste" });
}

/** The entries shown, by the beginning of their prompts. */
function shown(): string[] {
  const list = screen.getByRole("listbox", { name: "履歴" });
  return within(list)
    .queryAllByRole("option")
    .map((option) => option.querySelector(".prompt")?.textContent ?? "");
}

function search(): HTMLInputElement {
  return screen.getByRole("combobox", {
    name: "履歴を絞り込む",
  }) as HTMLInputElement;
}

async function openHistory(from: Element = document.body) {
  expect(
    await fireEvent.keyDown(from, { key: "r", ctrlKey: true }),
    "the browser's reload is stopped",
  ).toBe(false);
  await screen.findByRole("dialog", { name: "プロンプト履歴" });
  await waitFor(() => expect(shown().length).toBeGreaterThan(0));
}

describe("the history of the prompts", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    panels.history = false;
    panels.saving = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("opens by Ctrl+R wherever the keys are, and narrows by every word typed, the last used first", async () => {
    const desk = new FakeDesk();
    desk.remembered();
    await opened(desk);
    await write("something");
    await openHistory(field());
    expect(document.activeElement).toBe(search());
    expect(shown()).toEqual([
      "sky, sea, lighthouse",
      "a quiet street at dusk, lamps",
      "red hair, smile, ocean",
    ]);
    const first = within(
      screen.getByRole("listbox", { name: "履歴" }),
    ).getAllByRole("option")[0];
    expect(first.textContent).toContain("Square Turbo");
    expect(first.textContent).toContain("3回");

    await fireEvent.input(search(), { target: { value: "SEA  sky" } });
    await waitFor(() => expect(shown()).toEqual(["sky, sea, lighthouse"]));
    await fireEvent.input(search(), { target: { value: "nothing here" } });
    await waitFor(() => expect(shown()).toEqual([]));
    expect(screen.getByRole("dialog").textContent).toContain(
      "当たる履歴がありません",
    );
  });

  it("moves by the arrows and Ctrl with J and K, and brings the prompts back, which the undo takes back", async () => {
    const desk = new FakeDesk();
    desk.remembered();
    await opened(desk);
    await write("before, it was this");
    await write("only this", "ネガティブ");
    await openHistory();
    const chosen = () => search().getAttribute("aria-activedescendant");
    expect(chosen()).toBe("history-3");
    await fireEvent.keyDown(search(), { key: "ArrowDown" });
    expect(chosen()).toBe("history-2");
    await fireEvent.keyDown(search(), { key: "j", ctrlKey: true });
    expect(chosen()).toBe("history-1");
    await fireEvent.keyDown(search(), { key: "j", ctrlKey: true });
    expect(chosen(), "no going past the last").toBe("history-1");
    await fireEvent.keyDown(search(), { key: "k", ctrlKey: true });
    expect(chosen()).toBe("history-2");

    await fireEvent.keyDown(search(), { key: "Enter" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(field().value).toBe("a quiet street at dusk, lamps");
    expect(field("ネガティブ").value).toBe("");
    expect(form.draft.positive).toBe("a quiet street at dusk, lamps");
    expect(document.activeElement).toBe(field());
    // the model and the size stay as they were
    expect(models.chosen).toBe("square-turbo");
  });

  it("tells while it reads, shows the entry chosen whole with its buttons in reach of Tab, and keeps Tab within", async () => {
    const desk = new FakeDesk();
    desk.remembered();
    desk.history[1].negative = "blurry";
    await opened(desk);
    await openHistory();
    const release = desk.holdHistory("lamps");
    await fireEvent.input(search(), { target: { value: "lamps" } });
    expect(
      await screen.findByText("読み込み中…"),
      "told while the answer is awaited",
    ).toBeTruthy();
    release();
    await waitFor(() =>
      expect(shown()).toEqual(["a quiet street at dusk, lamps"]),
    );
    expect(screen.queryByText("読み込み中…")).toBeNull();
    const chosen = within(
      screen.getByRole("listbox", { name: "履歴" }),
    ).getAllByRole("option")[0];
    expect(chosen.textContent).toContain("ネガティブ: blurry");
    const buttons = within(chosen).getAllByRole("button");
    expect(buttons.map((button) => button.tabIndex)).toEqual([0, 0]);

    // Tab goes round within, from the last that Tab stops on
    buttons[1].focus();
    expect(await fireEvent.keyDown(buttons[1], { key: "Tab" })).toBe(false);
    expect(
      screen.getByRole("dialog").contains(document.activeElement),
      "not out to the page",
    ).toBe(true);
  });

  it("brings the model and the size and count back too by Shift+Enter", async () => {
    const desk = new FakeDesk();
    desk.remembered();
    await opened(desk);
    await openHistory();
    await fireEvent.keyDown(search(), { key: "ArrowDown" });
    await fireEvent.keyDown(search(), { key: "Enter", shiftKey: true });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(form.draft.positive).toBe("a quiet street at dusk, lamps");
    expect(models.chosen).toBe("plain-krea");
    expect([form.draft.width, form.draft.height, form.draft.count]).toEqual([
      1216, 832, 4,
    ]);
  });

  it("lets an entry go once that is confirmed, Cancel first", async () => {
    const desk = new FakeDesk();
    desk.remembered();
    await opened(desk);
    await openHistory();
    await fireEvent.keyDown(search(), { key: "d", ctrlKey: true });
    const confirm = await screen.findByRole("dialog", { name: "履歴から消す" });
    expect(document.activeElement?.textContent?.trim()).toBe("キャンセル");
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "消す" }),
    );
    await waitFor(() =>
      expect(shown()).toEqual([
        "a quiet street at dusk, lamps",
        "red hair, smile, ocean",
      ]),
    );
    expect(desk.history.map((entry) => entry.id)).toEqual([2, 1]);
    await waitFor(() => expect(document.activeElement).toBe(search()));
  });

  it("tells an empty history as a state of its own, and opens from the settings", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await toScreen("設定");
    await fireEvent.click(
      await screen.findByRole("button", { name: "プロンプト履歴" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "プロンプト履歴",
    });
    await waitFor(() =>
      expect(dialog.textContent).toContain("履歴はまだありません"),
    );
  });

  it("opens over the settings without leaving them behind, and navigates only when restoring", async () => {
    const desk = new FakeDesk();
    desk.remembered();
    await opened(desk);
    await toScreen("設定");
    await waitFor(() => expect(router.screen).toBe("settings"));
    const button = await screen.findByRole("button", {
      name: "プロンプト履歴",
    });
    button.focus();
    await fireEvent.click(button);
    await screen.findByRole("dialog", { name: "プロンプト履歴" });
    await waitFor(() => expect(shown().length).toBeGreaterThan(0));
    expect(router.screen).toBe("settings");

    await fireEvent.keyDown(search(), { key: "Escape" });
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "プロンプト履歴" }),
      ).toBeNull(),
    );
    expect(router.screen).toBe("settings");
    await waitFor(() => expect(document.activeElement).toBe(button));

    await openHistory();
    expect(router.screen).toBe("settings");
    await fireEvent.keyDown(search(), { key: "Enter" });
    await waitFor(() => expect(router.screen).toBe("gacha"));
  });

  it("restores an img2img history entry into Img2ImgDialog without routing to EditForm or losing SDXL settings", async () => {
    const desk = new FakeDesk();
    desk.controlnets = [
      {
        id: "sdxl-union",
        family: "sdxl",
        name: "SDXL Union ProMax",
        kind: "union",
        types: ["openpose", "depth"],
        available: true,
        missing: [],
      },
    ];
    const source = desk.shelved("gacha", { width: 1024, height: 1344 });
    desk.history.push({
      id: 90,
      kind: "edit",
      inputs: [source.id],
      positive: "1girl, sunset, rooftop",
      negative: "lowres, watermark",
      model: "tall-xl",
      width: 832,
      height: 1216,
      count: 3,
      seed: 123,
      uses: 1,
      first_used: Date.now() - 5000,
      last_used: Date.now() - 5000,
      gacha: null,
      picture: null,
      strength: 0.45,
      masked: false,
      controlnets: [
        {
          controlnet: "sdxl-union",
          mode: "openpose",
          image_id: 55,
          strength: 0.9,
          start_percent: 0.0,
          end_percent: 0.8,
        },
      ],
    });
    await opened(desk);
    await fireEvent.keyDown(document.body, { key: "r", ctrlKey: true });
    const modal = await screen.findByRole("dialog", { name: "プロンプト履歴" });
    await fireEvent.click(within(modal).getByRole("radio", { name: "加工" }));
    await waitFor(() => expect(shown()).toEqual(["1girl, sunset, rooftop"]));

    await fireEvent.keyDown(search(), { key: "Enter" });
    const dialog = await screen.findByRole("dialog", {
      name: "差分を作る (img2img)",
    });
    expect(router.screen).not.toBe("edit");
    expect(
      (within(dialog).getByLabelText("モデル") as HTMLSelectElement).value,
    ).toBe("tall-xl");
    expect(
      (within(dialog).getByLabelText("プロンプト") as HTMLTextAreaElement)
        .value,
    ).toBe("1girl, sunset, rooftop");
    expect(
      (within(dialog).getByLabelText("ネガティブ") as HTMLTextAreaElement)
        .value,
    ).toBe("lowres, watermark");
    expect(
      (
        within(dialog).getByLabelText(
          "変化の強さ (denoise)",
        ) as HTMLInputElement
      ).value,
    ).toBe("0.45");
    expect(
      (within(dialog).getByLabelText("枚数") as HTMLInputElement).value,
    ).toBe("3");
    expect(dialog.querySelectorAll("[data-cn-slot]").length).toBe(1);
  });

  it("falls back to GachaForm (never EditForm) when restoring an img2img history entry whose source picture was deleted", async () => {
    const desk = new FakeDesk();
    desk.history.push({
      id: 91,
      kind: "edit",
      inputs: [99999],
      positive: "1girl, winter coat",
      negative: "blurry",
      model: "tall-xl",
      width: 832,
      height: 1216,
      count: 4,
      seed: 10,
      uses: 1,
      first_used: Date.now() - 3000,
      last_used: Date.now() - 3000,
      gacha: null,
      picture: null,
      strength: 0.6,
      masked: false,
    });
    await opened(desk);
    await fireEvent.keyDown(document.body, { key: "r", ctrlKey: true });
    const modal = await screen.findByRole("dialog", { name: "プロンプト履歴" });
    await fireEvent.click(within(modal).getByRole("radio", { name: "加工" }));
    await waitFor(() => expect(shown()).toEqual(["1girl, winter coat"]));

    await fireEvent.keyDown(search(), { key: "Enter" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(models.chosen).toBe("tall-xl"));
    expect(router.screen).toBe("gacha");
    expect(form.draft.positive).toBe("1girl, winter coat");
    expect(form.draft.negative).toBe("blurry");
    expect([form.draft.width, form.draft.height, form.draft.count]).toEqual([
      832, 1216, 4,
    ]);
  });
});
