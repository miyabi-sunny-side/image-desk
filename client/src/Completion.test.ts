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

/** Types `text` into the field as it is now, the caret at its end. */
async function type(text: string, label = "プロンプト") {
  const area = field(label);
  area.focus();
  await fireEvent.input(area, { target: { value: text } });
  area.setSelectionRange(text.length, text.length);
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

  it("offers the tags of what is typed, in romaji, kana or English, and goes on after one chosen", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);

    await type("aka");
    await screen.findByRole("listbox");
    expect(options()).toEqual(["red hair 赤髪 髪 1,000"]);
    expect(field().getAttribute("aria-expanded")).toBe("true");
    expect(field().getAttribute("aria-activedescendant")).toBe(
      "positive-option-0",
    );
    await key("Enter");
    expect(field().value).toBe("red hair, ");
    expect(field().selectionStart).toBe(10);
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(form.draft.positive).toBe("red hair, ");

    await type("red hair, えが");
    await screen.findByRole("listbox");
    expect(options()[0]).toContain("smile");
    await key("Tab");
    expect(field().value).toBe("red hair, smile, ");

    await type("red hair, smile, sun");
    await screen.findByRole("listbox");
    await key("Enter");
    expect(field().value).toBe("red hair, smile, sunset, ");
  });

  it("moves by the arrows and by Ctrl with J and K, closes by Escape for good, and draws by Ctrl+Enter", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("hair");
    await screen.findByRole("listbox");
    expect(options().map((one) => one.split(" ")[0])).toEqual(["red", "long"]);
    const selected = () => field().getAttribute("aria-activedescendant");
    await key("ArrowDown");
    expect(selected()).toBe("positive-option-1");
    expect(
      await key("j", { ctrlKey: true }),
      "the browser's Ctrl+J is stopped",
    ).toBe(false);
    expect(selected()).toBe("positive-option-0");
    await key("k", { ctrlKey: true });
    expect(selected()).toBe("positive-option-1");
    await key("ArrowUp", { ctrlKey: true });
    expect(selected()).toBe("positive-option-0");

    // Escape closes it, and the same item does not open it again
    expect(await key("Escape")).toBe(false);
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(document.activeElement, "the field keeps the keys").toBe(field());
    await fireEvent.click(field());
    expect(screen.queryByRole("listbox")).toBeNull();
    // a Ctrl+J with no list is the browser's
    expect(await key("j", { ctrlKey: true })).toBe(true);

    await type("hair, smi");
    await screen.findByRole("listbox");
    await key("Enter", { ctrlKey: true });
    await waitFor(() =>
      expect(
        desk.sent.filter((one) => one.path === "/api/gachas"),
      ).toHaveLength(1),
    );
  });

  it("leaves the keys of an IME that composes to it, and looks up what it composes", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("あか");
    await screen.findByRole("listbox");
    for (const name of ["Enter", "Tab", "ArrowDown"]) {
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
    await key("Enter");
    expect(field().value).toBe("sunset, ocean, (smile:1.2), ");

    // no candidate, no list
    await type("sunset, ocean, (smile:1.2), zzz");
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(screen.queryByRole("listbox")).toBeNull();

    await fireEvent.click(
      within(hint).getByRole("link", { name: "設定を開く" }),
    );
    await waitFor(() => expect(router.screen).toBe("settings"));
  });

  it("weighs the item at the caret by Ctrl and the arrows while no list is open, in either field", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("sky, red hair, smile");
    field().setSelectionRange(9, 9);
    expect(await key("ArrowUp", { ctrlKey: true })).toBe(false);
    expect(field().value).toBe("sky, (red hair:1.1), smile");
    // the caret stays where the next step goes on from
    await key("ArrowUp", { ctrlKey: true });
    expect(field().value).toBe("sky, (red hair:1.2), smile");
    await key("ArrowDown", { ctrlKey: true });
    await key("ArrowDown", { ctrlKey: true });
    expect(field().value).toBe("sky, red hair, smile");

    await type("sun", "ネガティブ");
    await screen.findByRole("listbox");
    await key("Enter", {}, "ネガティブ");
    expect(field("ネガティブ").value).toBe("sunset, ");
    expect(form.draft.negative).toBe("sunset, ");
  });

  it("shows what the model chosen is sent, the tags apart from the text, and the weights it reads", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    await opened(desk);
    await type("red hair, (smile:1.2), a quiet street");
    const sent = await screen.findByRole("region", { name: "送る文" });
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
    expect(sent.textContent).toContain("Krea 2・重みは使わない");
    expect(sent.textContent).toContain(
      "このモデルは重みを読まないため、重みを外して送ります",
    );
  });
});
