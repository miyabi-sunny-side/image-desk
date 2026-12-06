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
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { panels } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";
import { toScreen } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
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

/** The sets listed on their screen, by their labels. */
function listed(): string[] {
  return [...document.querySelectorAll("[data-set] .name")].map(
    (label) => label.firstChild?.textContent?.trim() ?? "",
  );
}

describe("the prompt sets", () => {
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

  it("keeps what is chosen in a prompt, or the whole of it, by Ctrl+S, and the candidates offer it at once", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });
    await write("sky, sunset, ocean, a boat");
    field().setSelectionRange(5, 18);
    expect(
      await fireEvent.keyDown(field(), { key: "s", ctrlKey: true }),
      "the browser's save is stopped",
    ).toBe(false);
    const dialog = await screen.findByRole("dialog", {
      name: "セットとして保存",
    });
    expect((screen.getByLabelText("中身") as HTMLTextAreaElement).value).toBe(
      "sunset, ocean",
    );
    expect(document.activeElement).toBe(screen.getByLabelText("ラベル"));
    await fireEvent.input(screen.getByLabelText("ラベル"), {
      target: { value: "Seaside" },
    });
    await fireEvent.input(screen.getByLabelText("読み（かな・任意）"), {
      target: { value: "うみべ" },
    });
    await fireEvent.submit(dialog.querySelector("form")!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.sets).toEqual([
      expect.objectContaining({
        label: "Seaside",
        reading: "うみべ",
        body: "sunset, ocean",
      }),
    ]);
    await waitFor(() =>
      expect(document.activeElement, "back to the prompt").toBe(field()),
    );
    expect(field().value, "the prompt stays as it was").toBe(
      "sky, sunset, ocean, a boat",
    );

    // nothing chosen: the whole of the field
    await write("evening, city", "ネガティブ");
    await fireEvent.keyDown(field("ネガティブ"), { key: "s", ctrlKey: true });
    await screen.findByRole("dialog", { name: "セットとして保存" });
    expect((screen.getByLabelText("中身") as HTMLTextAreaElement).value).toBe(
      "evening, city",
    );
  });

  it("refuses a label another set has, and tells why", async () => {
    const desk = new FakeDesk();
    desk.sets = [
      { id: 1, label: "Seaside", reading: null, body: "sunset, ocean" },
    ];
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });
    await write("sky");
    await fireEvent.keyDown(field(), { key: "s", ctrlKey: true });
    const dialog = await screen.findByRole("dialog", {
      name: "セットとして保存",
    });
    await fireEvent.input(screen.getByLabelText("ラベル"), {
      target: { value: "Seaside" },
    });
    await fireEvent.submit(dialog.querySelector("form")!);
    expect(
      await within(dialog).findByText(/同じラベルのセットがあります/),
    ).toBeTruthy();
    expect(screen.getByLabelText("ラベル").getAttribute("aria-invalid")).toBe(
      "true",
    );
    expect(desk.sets).toHaveLength(1);
  });

  it("are listed on a screen of their own, changed and let go of there", async () => {
    const desk = new FakeDesk();
    desk.sets = [
      { id: 1, label: "Seaside", reading: "うみべ", body: "sunset, ocean" },
      { id: 2, label: "Evening", reading: null, body: "evening, city" },
    ];
    await opened(desk);
    await toScreen("プロンプトセット");
    await waitFor(() => expect(router.screen).toBe("sets"));
    expect(window.location.pathname).toBe("/sets");
    await waitFor(() => expect(listed()).toEqual(["Seaside", "Evening"]));

    await fireEvent.click(
      screen.getByRole("button", { name: "「Evening」を変える" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "セットを変える",
    });
    await fireEvent.input(screen.getByLabelText("ラベル"), {
      target: { value: "Dusk" },
    });
    await fireEvent.submit(dialog.querySelector("form")!);
    await waitFor(() => expect(listed()).toEqual(["Dusk", "Seaside"]));
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole("button", { name: "「Dusk」を変える" }),
      ),
    );

    await fireEvent.click(
      screen.getByRole("button", { name: "「Seaside」を消す" }),
    );
    const confirm = await screen.findByRole("dialog", { name: "セットを消す" });
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "消す" }),
    );
    await waitFor(() => expect(listed()).toEqual(["Dusk"]));
    expect(desk.sets.map((set) => set.label)).toEqual(["Dusk"]);

    // a new one, from the screen
    await fireEvent.click(screen.getByRole("button", { name: "新しいセット" }));
    const making = await screen.findByRole("dialog", {
      name: "セットとして保存",
    });
    await fireEvent.input(screen.getByLabelText("ラベル"), {
      target: { value: "Morning" },
    });
    await fireEvent.input(screen.getByLabelText("中身"), {
      target: { value: "morning, sky" },
    });
    await fireEvent.submit(making.querySelector("form")!);
    await waitFor(() => expect(listed()).toEqual(["Morning", "Dusk"]));
  });

  it("puts the keys back on the button that would remove a set, however its asking is called off", async () => {
    const desk = new FakeDesk();
    desk.sets = [
      { id: 1, label: "Seaside", reading: null, body: "sunset, ocean" },
    ];
    go("sets");
    await opened(desk);
    await waitFor(() => expect(listed()).toEqual(["Seaside"]));
    const remove = () =>
      screen.getByRole("button", { name: "「Seaside」を消す" });
    for (const how of ["cancel", "escape", "scrim"] as const) {
      await fireEvent.click(remove());
      const confirm = await screen.findByRole("dialog", {
        name: "セットを消す",
      });
      if (how === "cancel") {
        await fireEvent.click(
          within(confirm).getByRole("button", { name: "キャンセル" }),
        );
      } else if (how === "escape") {
        await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
      } else {
        await fireEvent.click(document.querySelector(".scrim")!);
      }
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      await waitFor(() => expect(document.activeElement, how).toBe(remove()));
    }
    expect(desk.sets).toHaveLength(1);
  });

  it("are kept by Ctrl+Enter from the dialog, without the separators at the end, and not by the Enter of an IME", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });
    await write("red kettle, red hair, ");
    // from a cell, Ctrl+S keeps the prompt used last
    field().blur();
    expect(
      await fireEvent.keyDown(document.body, { key: "s", ctrlKey: true }),
      "the browser's save is stopped wherever the keys are",
    ).toBe(false);
    const dialog = await screen.findByRole("dialog", {
      name: "セットとして保存",
    });
    expect((screen.getByLabelText("中身") as HTMLTextAreaElement).value).toBe(
      "red kettle, red hair",
    );
    const label = screen.getByLabelText("ラベル");
    await fireEvent.input(label, { target: { value: "Kettle" } });
    for (const composing of [{ isComposing: true }, { keyCode: 229 }]) {
      expect(
        await fireEvent.keyDown(label, { key: "Enter", ...composing }),
      ).toBe(false);
    }
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(desk.sets, "nothing kept by the IME's Enter").toEqual([]);
    await fireEvent.input(screen.getByLabelText("中身"), {
      target: { value: "red kettle, red hair,  " },
    });
    await fireEvent.keyDown(screen.getByLabelText("中身"), {
      key: "Enter",
      ctrlKey: true,
    });
    await waitFor(() => expect(desk.sets).toHaveLength(1));
    expect(desk.sets[0].body).toBe("red kettle, red hair");
    await waitFor(() => expect(dialog.isConnected).toBe(false));
  });

  it("tells an empty list as a state of its own", async () => {
    const desk = new FakeDesk();
    go("sets");
    await opened(desk);
    await waitFor(() => expect(router.screen).toBe("sets"));
    expect(await screen.findByText(/セットはまだありません/)).toBeTruthy();
  });

  it("saves with a category, filters by category tab, and seeds default presets", async () => {
    const desk = new FakeDesk();
    go("sets");
    await opened(desk);
    await waitFor(() => expect(router.screen).toBe("sets"));

    await fireEvent.click(screen.getByRole("button", { name: "新しいセット" }));
    const dialog = await screen.findByRole("dialog", {
      name: "セットとして保存",
    });
    await fireEvent.input(screen.getByLabelText("ラベル"), {
      target: { value: "斜め構図" },
    });
    await fireEvent.change(screen.getByLabelText("カテゴリ"), {
      target: { value: "composition" },
    });
    await fireEvent.input(screen.getByLabelText("中身"), {
      target: { value: "dutch angle" },
    });
    await fireEvent.submit(dialog.querySelector("form")!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.sets[0].category).toBe("composition");

    // Seed built-in presets
    await fireEvent.click(
      screen.getByRole("button", { name: "定番を取り込む" }),
    );
    await waitFor(() =>
      expect(screen.getByRole("status").textContent).toContain("3件取り込み"),
    );

    // Filter by pose tab
    await fireEvent.click(screen.getByRole("tab", { name: "ポーズ・動き" }));
    await waitFor(() => expect(listed()).toEqual(["ピースサイン"]));

    // Filter by composition tab
    await fireEvent.click(screen.getByRole("tab", { name: "構図" }));
    await waitFor(() => expect(listed()).toEqual(["バストアップ", "斜め構図"]));
  });
});
