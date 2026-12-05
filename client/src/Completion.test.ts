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
import PromptField from "./lib/PromptField.svelte";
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

/** Writes `text` into the field as an input of `kind` would, the caret at its end. */
async function type(text: string, label = "プロンプト", kind = "insertText") {
  const area = field(label);
  area.focus();
  area.value = text;
  area.setSelectionRange(text.length, text.length);
  await fireEvent.input(area, { inputType: kind });
}

/** Waits a moment for answers that are not to come. */
function moment() {
  return new Promise((resolve) => setTimeout(resolve, 20));
}

function key(name: string, more: KeyboardEventInit = {}, label = "プロンプト") {
  return fireEvent.keyDown(field(label), { key: name, ...more });
}

function options(): string[] {
  return within(screen.getByRole("listbox"))
    .getAllByRole("option")
    .map((option) => option.textContent?.replace(/\s+/g, " ").trim() ?? "");
}

describe("the completion of a prompt", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("opens with nothing chosen: Tab takes the first, Enter the one chosen, and typing goes on", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);

    await type("aka");
    await screen.findByRole("listbox");
    expect(options()).toEqual(["red hair 髪 1,000 赤髪"]);
    expect(field().getAttribute("aria-expanded")).toBe("true");
    expect(field().getAttribute("aria-controls")).toBe("positive-candidates");
    expect(
      field().hasAttribute("aria-activedescendant"),
      "nothing chosen",
    ).toBe(false);
    expect(await key("Tab")).toBe(false);
    expect(field().value).toBe("red hair, ");
    expect(field().selectionStart).toBe(10);
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(field().getAttribute("aria-expanded")).toBe("false");
    expect(field().hasAttribute("aria-controls"), "no list to point at").toBe(
      false,
    );
    expect(form.draft.positive).toBe("red hair, ");

    // an IME's composing looks up too
    await type("red hair, えが", "プロンプト", "insertCompositionText");
    await screen.findByRole("listbox");
    await key("ArrowDown");
    expect(field().getAttribute("aria-activedescendant")).toBe(
      "positive-option-0",
    );
    expect(await key("Enter")).toBe(false);
    expect(field().value).toBe("red hair, smile, ");

    await type("red hair, smile, sun");
    await screen.findByRole("listbox");
    await key("ArrowDown");
    await key("Tab");
    expect(field().value).toBe("red hair, smile, sunset, ");
  });

  it("leaves Enter a line break and a bare ↑ the caret's while nothing is chosen", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    // a word written out, which a candidate begins with
    await type("red");
    await screen.findByRole("listbox");
    expect(await key("Enter"), "the line break is the field's").toBe(true);
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(field().value).toBe("red");

    await type("red\nsmi");
    await screen.findByRole("listbox");
    expect(await key("ArrowUp")).toBe(true);
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("moves into the list and back to nothing chosen, not round, and closes by Escape", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("hair");
    await screen.findByRole("listbox");
    expect(options().map((one) => one.split(" ")[0])).toEqual(["red", "long"]);
    const chosen = () => field().getAttribute("aria-activedescendant");
    expect(await key("j", { ctrlKey: true }), "the browser's Ctrl+J").toBe(
      false,
    );
    expect(chosen()).toBe("positive-option-0");
    await key("ArrowDown", { ctrlKey: true });
    expect(chosen()).toBe("positive-option-1");
    await key("ArrowDown");
    expect(chosen(), "no going round").toBe("positive-option-1");
    await key("k", { ctrlKey: true });
    expect(chosen()).toBe("positive-option-0");
    expect(await key("ArrowUp", { ctrlKey: true })).toBe(false);
    expect(chosen(), "above the first is nothing").toBeNull();
    expect(screen.getByRole("listbox")).toBeTruthy();
    expect(await key("ArrowUp", { ctrlKey: true }), "nothing above").toBe(
      false,
    );
    expect(chosen()).toBeNull();

    expect(await key("Escape")).toBe(false);
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(document.activeElement, "the field keeps the keys").toBe(field());
    // a Ctrl+J with no list is the browser's
    expect(await key("j", { ctrlKey: true })).toBe(true);
  });

  it("opens on typing and deleting alone, not on moving the caret, a click, a paste or an undo", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("sky, red hair", "プロンプト", "insertFromPaste");
    await moment();
    expect(screen.queryByRole("listbox")).toBeNull();
    field().setSelectionRange(8, 8);
    await key("ArrowLeft");
    await fireEvent.keyUp(field(), { key: "ArrowLeft" });
    await fireEvent.click(field());
    await moment();
    expect(screen.queryByRole("listbox")).toBeNull();
    await type("sky, red hai", "プロンプト", "historyUndo");
    await moment();
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(field().selectionStart, "nothing left chosen").toBe(
      field().selectionEnd,
    );

    await type("sky, red ha", "プロンプト", "deleteContentBackward");
    await screen.findByRole("listbox");
    // the caret moved: the list of where it was closes
    expect(await key("ArrowLeft"), "the caret moves").toBe(true);
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("closes the list on drawing by Ctrl+Enter", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("hair, smi");
    await screen.findByRole("listbox");
    await key("ArrowDown");
    await key("Enter", { ctrlKey: true });
    await waitFor(() =>
      expect(
        desk.sent.filter((one) => one.path === "/api/gachas"),
      ).toHaveLength(1),
    );
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(field().value).toBe("hair, smi");
  });

  it("leaves the keys of an IME that composes to it", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("あか", "プロンプト", "insertCompositionText");
    await screen.findByRole("listbox");
    await key("ArrowDown");
    for (const name of ["Enter", "Tab", "ArrowDown", "Escape"]) {
      expect(await key(name, { isComposing: true }), name).toBe(true);
    }
    expect(await key("Enter", { keyCode: 229 })).toBe(true);
    expect(field().value).toBe("あか");
    expect(field().getAttribute("aria-activedescendant")).toBe(
      "positive-option-0",
    );
  });

  it("lets an answer to what was typed before go when a later one is asked", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    const release = desk.hold("lo");
    await type("lo");
    await type("red");
    await screen.findByRole("listbox");
    expect(options()[0]).toContain("red hair");
    release();
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(options()).toHaveLength(1);
    expect(options()[0]).toContain("red hair");
  });

  it("offers the sets alone without a dictionary, and tells where to fetch one", async () => {
    const desk = new FakeDesk();
    desk.sets = [
      {
        id: 1,
        label: "Seaside",
        reading: "うみべ",
        body: "sunset, ocean, (smile:1.2)",
      },
    ];
    await opened(desk);
    const hint = screen.getByText(/タグの補完は辞典を取得すると使えます/);
    await type("sea");
    await screen.findByRole("listbox");
    expect(options()).toEqual(["[SET] Seaside sunset, ocean, (smile:1.2)"]);
    await key("Tab");
    expect(field().value).toBe("sunset, ocean, (smile:1.2), ");

    // no candidate, no list
    await type("sunset, ocean, (smile:1.2), zzz");
    await moment();
    expect(screen.queryByRole("listbox")).toBeNull();

    await fireEvent.click(
      within(hint).getByRole("link", { name: "設定を開く" }),
    );
    await waitFor(() => expect(router.screen).toBe("settings"));
  });

  it("weighs an item already written, the caret kept on its letter, in either field", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("sky, red hair, smile", "プロンプト", "insertFromPaste");
    field().setSelectionRange(10, 10);
    await key("ArrowLeft");
    field().setSelectionRange(9, 9);
    expect(await key("ArrowUp", { ctrlKey: true })).toBe(false);
    expect(field().value).toBe("sky, (red hair:1.1), smile");
    expect(field().selectionStart).toBe(10);
    await key("ArrowUp", { ctrlKey: true });
    expect(field().value).toBe("sky, (red hair:1.2), smile");
    expect(field().selectionStart).toBe(10);
    await key("ArrowDown", { ctrlKey: true });
    await key("ArrowDown", { ctrlKey: true });
    expect(field().value).toBe("sky, red hair, smile");
    expect(field().selectionStart).toBe(9);
    expect(screen.queryByRole("listbox")).toBeNull();

    await type("sun", "ネガティブ");
    await screen.findByRole("listbox");
    await key("Tab", {}, "ネガティブ");
    expect(field("ネガティブ").value).toBe("sunset, ");
    expect(form.draft.negative).toBe("sunset, ");
  });

  it("shows what the model chosen is sent, the tags apart from the text, and the weights it reads", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    // the box stands before anything is written, so that nothing below it moves
    const sent = screen.getByRole("region", { name: "送る文" });
    expect(sent.textContent).toContain(
      "プロンプトを書くと、選んだモデルへ送る文がここに出ます",
    );
    const whole = within(sent).getByRole("button", {
      name: "送る文の全体を見る",
    });
    expect(whole.getAttribute("aria-expanded")).toBe("false");
    await type("red hair, (smile:1.2), a quiet street");
    await waitFor(() =>
      expect(
        sent.querySelector("[data-prompt=positive]")?.textContent?.trim(),
      ).toBe("red hair, (smile:1.2), a quiet street"),
    );
    expect(
      [...sent.querySelectorAll("[data-prompt=positive] .tag")].map(
        (one) => one.textContent,
      ),
    ).toEqual(["red hair", "(smile:1.2)"]);
    expect(
      sent.querySelector("[data-prompt=positive] .tag")?.getAttribute("title"),
    ).toBe("red_hair");
    expect(
      [...sent.querySelectorAll("[data-prompt=positive] .text")].map(
        (one) => one.textContent,
      ),
    ).toEqual(["a quiet street"]);
    expect(sent.textContent).toContain("Anima・重みを読む");

    await fireEvent.change(screen.getByRole("combobox", { name: "モデル" }), {
      target: { value: "plain-krea" },
    });
    await waitFor(() =>
      expect(
        sent.querySelector("[data-prompt=positive]")?.textContent?.trim(),
      ).toBe("red hair, smile, a quiet street"),
    );
    // said once, in the heading
    expect(sent.textContent?.match(/重み/g)).toEqual(["重み"]);
    expect(sent.textContent).toContain("Krea 2・重みは外して送る");

    await fireEvent.click(whole);
    expect(whole.getAttribute("aria-expanded")).toBe("true");
    expect(whole.getAttribute("aria-label")).toBe("送る文をたたむ");
  });

  it("keeps Ctrl+K from the browser's search bar in a field mounted alone, its list closed", async () => {
    render(PromptField, { props: { id: "alone", label: "指示" } });
    const area = screen.getByLabelText("指示");
    for (const name of ["k", "K"]) {
      expect(
        await fireEvent.keyDown(area, { key: name, ctrlKey: true }),
        `Ctrl+${name}`,
      ).toBe(false);
    }
    // with Shift, and alone, the key is not the page's
    expect(
      await fireEvent.keyDown(area, {
        key: "K",
        ctrlKey: true,
        shiftKey: true,
      }),
    ).toBe(true);
    expect(await fireEvent.keyDown(area, { key: "k" })).toBe(true);
  });
});
