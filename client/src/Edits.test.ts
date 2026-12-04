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
import { edit } from "./lib/edit.svelte";
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { imports } from "./lib/imports.svelte";
import { loras } from "./lib/loras.svelte";
import { panels } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
}

/** The cells of the shelf strip, by what they tell of themselves. */
function shelf(): string[] {
  return [
    ...document.querySelectorAll<HTMLElement>(
      "[data-region=finals] [data-cell]",
    ),
  ].map((cell) => cell.getAttribute("aria-label") ?? "");
}

function cell(id: number): HTMLElement {
  return document.querySelector<HTMLElement>(
    `[data-region=finals] [data-cell][data-id="${id}"]`,
  )!;
}

async function toEdits() {
  await fireEvent.click(screen.getByRole("link", { name: "加工" }));
  await waitFor(() => expect(router.screen).toBe("edit"));
  await screen.findByRole("form", { name: "加工" });
}

function inputs(): string[] {
  return [...document.querySelectorAll<HTMLElement>("[data-input]")].map(
    (chip) => chip.dataset.input ?? "",
  );
}

function picture(name: string, type = "image/png"): File {
  return new File([new Uint8Array([1, 2, 3])], name, { type });
}

describe("the shelf and the edits", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
    edit.draft = { model: null, inputs: [], prompt: "", count: 2, seed: null };
    edit.note = null;
    edit.refused = null;
    edit.errors = {};
    imports.failures = [];
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    panels.tags = false;
    panels.history = false;
    go("gacha");
    void feed.showKind(null);
    vi.unstubAllGlobals();
  });

  it("tells the kind of each picture of the shelf, and narrows to one kind", async () => {
    const desk = new FakeDesk();
    desk.shelved("gacha");
    desk.shelved("edit");
    desk.shelved("import", { name: "harbour.png" });
    await opened(desk);
    await waitFor(() => expect(shelf()).toHaveLength(3));
    expect(shelf()[0]).toContain("取り込み harbour.png");
    expect(shelf()[1]).toContain("加工");
    expect(shelf()[2]).toContain("本番");
    expect(
      [...document.querySelectorAll("[data-region=finals] .mark")].map(
        (mark) => mark.textContent,
      ),
      "told in words, not by colour alone",
    ).toEqual(["取り込み", "加工"]);

    await fireEvent.change(screen.getByLabelText("棚の絵の種類"), {
      target: { value: "edit" },
    });
    await waitFor(() => expect(shelf()).toHaveLength(1));
    expect(shelf()[0]).toContain("加工");
  });

  it("brings pictures by a file chosen, a drop and a paste, and tells why one is refused", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    const chooser = document.querySelector<HTMLInputElement>("[data-import]")!;
    Object.defineProperty(chooser, "files", {
      value: [picture("hill.png"), picture("notes.txt", "text/plain")],
      configurable: true,
    });
    await fireEvent.change(chooser);
    await waitFor(() => expect(shelf()).toHaveLength(1));
    expect(shelf()[0]).toContain("取り込み hill.png");
    expect(
      screen.getByText(
        "取り込めませんでした: notes.txt: PNG・JPEG・WebPではありません",
      ),
    ).toBeTruthy();

    await fireEvent.drop(window, {
      dataTransfer: {
        types: ["Files"],
        files: [picture("cliff.webp", "image/webp")],
      },
    });
    await waitFor(() => expect(shelf()).toHaveLength(2));
    expect(shelf()[0]).toContain("cliff.webp");

    desk.importRefusal = "the picture is broken";
    await fireEvent.paste(document.body, {
      clipboardData: { files: [picture("pasted.png")] },
    });
    expect(
      await screen.findByText(
        "取り込めませんでした: pasted.png: the picture is broken",
      ),
    ).toBeTruthy();
    expect(shelf()).toHaveLength(2);
  });

  it("takes pictures from the viewer, by a on a cell and from the shelf, in order, up to what the model takes", async () => {
    const desk = new FakeDesk();
    const first = desk.shelved("gacha");
    const second = desk.shelved("import");
    const third = desk.shelved("edit");
    await opened(desk);
    await waitFor(() => expect(shelf()).toHaveLength(3));

    // a on a cell of the gachas hands it on, and the edits are shown
    cell(first.id).focus();
    await fireEvent.keyDown(cell(first.id), { key: "a" });
    await waitFor(() => expect(router.screen).toBe("edit"));
    await screen.findByRole("form", { name: "加工" });
    await fireEvent.change(screen.getByLabelText("加工のモデル"), {
      target: { value: "two-edit" },
    });
    expect(inputs()).toEqual([String(first.id)]);

    // from the viewer
    await fireEvent.click(cell(second.id));
    await fireEvent.click(
      await screen.findByRole("button", { name: "加工へ渡す" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(inputs()).toEqual([String(first.id), String(second.id)]);
    expect(screen.getByText("2/2")).toBeTruthy();

    // one more than the model takes is refused, with why
    cell(third.id).focus();
    await fireEvent.keyDown(cell(third.id), { key: "a" });
    expect(await screen.findByText("このモデルは2枚までです")).toBeTruthy();
    expect(inputs()).toHaveLength(2);

    await fireEvent.click(screen.getByRole("button", { name: "2枚目を前へ" }));
    expect(inputs()).toEqual([String(second.id), String(first.id)]);
    await fireEvent.click(
      screen.getByRole("button", { name: "指示に2枚目の札を入れる" }),
    );
    expect((screen.getByLabelText("指示") as HTMLTextAreaElement).value).toBe(
      "<Picture 2>",
    );
    await fireEvent.click(screen.getByRole("button", { name: "1枚目を外す" }));
    expect(inputs()).toEqual([String(first.id)]);

    // from the shelf, in a dialog
    await fireEvent.click(screen.getByRole("button", { name: "棚から選ぶ" }));
    const picker = await screen.findByRole("dialog", { name: "棚から選ぶ" });
    await fireEvent.click(
      within(picker).getByRole("button", { name: `加工 ${third.id}` }),
    );
    expect(inputs()).toEqual([String(first.id), String(third.id)]);
    expect(
      within(picker)
        .getByRole("button", { name: `加工 ${third.id}（2枚目）` })
        .getAttribute("aria-pressed"),
    ).toBe("true");
  });

  it("asks for the edit, whose pictures wait on the shelf, and tells why one is refused", async () => {
    const desk = new FakeDesk();
    const source = desk.shelved("gacha");
    const waiting = desk.shelved("gacha", { state: "waiting" });
    await opened(desk);
    await toEdits();
    edit.add(source.id);
    const instruction = screen.getByLabelText("指示") as HTMLTextAreaElement;
    await fireEvent.input(instruction, {
      target: { value: "make <Picture 1> a night scene" },
    });
    await fireEvent.keyDown(instruction, { key: "Enter", ctrlKey: true });
    await waitFor(() =>
      expect(desk.sent.some((one) => one.path === "/api/edits")).toBe(true),
    );
    expect(desk.sent.find((one) => one.path === "/api/edits")?.body).toEqual({
      model: "two-edit",
      inputs: [source.id],
      prompt: "make <Picture 1> a night scene",
      count: 2,
    });
    await waitFor(() =>
      expect(shelf().filter((label) => label.includes("加工"))).toHaveLength(2),
    );
    expect(shelf()[0]).toContain("待機中");

    edit.draft.inputs = [waiting.id];
    await fireEvent.click(screen.getByRole("button", { name: "加工する" }));
    expect(
      await screen.findByText(
        `頼めませんでした: picture ${waiting.id} is not drawn yet`,
      ),
    ).toBeTruthy();
  });

  it("reads the models when the page opens on the edits", async () => {
    const desk = new FakeDesk();
    go("edit");
    await opened(desk);
    const select = (await screen.findByLabelText(
      "加工のモデル",
    )) as HTMLSelectElement;
    await waitFor(() => expect(select.value).toBe("two-edit"));
    expect([...select.options].map((option) => option.value)).toEqual([
      "two-edit",
      "many-edit",
    ]);
  });

  it("keeps the place of the edits and tells why where no model edits pictures", async () => {
    const desk = new FakeDesk();
    desk.editsAvailable = false;
    await opened(desk);
    await toEdits();
    expect(screen.getByRole("status").textContent).toContain(
      "加工の系統のモデルがまだ使えません",
    );
    expect(
      (screen.getByRole("button", { name: "加工する" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
  });

  it("converts the prompt into words or tags only with an LLM, as typing would, and tells a failure", async () => {
    const quiet = new FakeDesk();
    await opened(quiet);
    expect(screen.queryByRole("button", { name: "文章に" })).toBeNull();
    cleanup();

    const desk = new FakeDesk();
    desk.llm = true;
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });
    const prompt = screen.getByLabelText("プロンプト") as HTMLTextAreaElement;
    await fireEvent.input(prompt, { target: { value: "lighthouse, cliff" } });
    expect(
      screen.getAllByRole("button", { name: "文章に" }),
      "on the prompt, not the negative",
    ).toHaveLength(1);
    const release = desk.hold("convert");
    await fireEvent.click(screen.getByRole("button", { name: "文章に" }));
    await waitFor(() =>
      expect(
        screen
          .getByRole("button", { name: "文章に" })
          .getAttribute("aria-busy"),
      ).toBe("true"),
    );
    release();
    await waitFor(() =>
      expect(prompt.value).toBe("A picture of lighthouse, cliff."),
    );
    expect(form.draft.positive).toBe("A picture of lighthouse, cliff.");

    desk.converting = "the LLM did not answer in time";
    await fireEvent.click(screen.getByRole("button", { name: "タグに" }));
    expect(
      await screen.findByText(
        "変換できませんでした: the LLM did not answer in time",
      ),
    ).toBeTruthy();
    expect(prompt.value, "the prompt stays").toBe(
      "A picture of lighthouse, cliff.",
    );
  });

  it("opens the history of the edits first on the edits, and brings an edit back with its pictures", async () => {
    const desk = new FakeDesk();
    const kept = desk.shelved("gacha");
    desk.remembered();
    desk.history.unshift({
      id: 9,
      kind: "edit",
      positive: "put <Picture 2> in front of <Picture 1>",
      negative: "",
      model: "many-edit",
      width: 1024,
      height: 1024,
      count: 3,
      seed: 1,
      uses: 1,
      first_used: 1,
      last_used: 2,
      gacha: null,
      picture: null,
      inputs: [kept.id, 999],
    });
    await opened(desk);
    await toEdits();
    await fireEvent.keyDown(document.body, { key: "r", ctrlKey: true });
    const dialog = await screen.findByRole("dialog", {
      name: "プロンプト履歴",
    });
    expect(
      within(dialog)
        .getByRole("button", { name: "加工" })
        .getAttribute("aria-pressed"),
    ).toBe("true");
    await waitFor(() =>
      expect(within(dialog).getAllByRole("option")).toHaveLength(1),
    );
    await fireEvent.keyDown(
      screen.getByRole("combobox", { name: "履歴を絞り込む" }),
      {
        key: "Enter",
      },
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect((screen.getByLabelText("指示") as HTMLTextAreaElement).value).toBe(
      "put <Picture 2> in front of <Picture 1>",
    );
    await waitFor(() => expect(inputs()).toEqual([String(kept.id)]));
    expect(screen.getByText("2枚目の絵は棚にもうありません")).toBeTruthy();
    expect(edit.draft.count).toBe(3);
  });

  it("lists the shelf on a screen of its own, the keys moving among its cells", async () => {
    const desk = new FakeDesk();
    const older = desk.shelved("gacha");
    const newer = desk.shelved("import");
    await opened(desk);
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
    await fireEvent.click(await screen.findByRole("button", { name: "棚" }));
    await waitFor(() => expect(router.screen).toBe("shelf"));
    expect(window.location.pathname).toBe("/shelf");
    await waitFor(() => expect(shelf()).toHaveLength(2));
    expect(document.querySelector(".shelf-screen p")?.textContent).toContain(
      "ここまで（2枚）",
    );
    cell(newer.id).focus();
    await fireEvent.keyDown(cell(newer.id), { key: "a" });
    await waitFor(() => expect(router.screen).toBe("edit"));
    expect(edit.draft.inputs).toEqual([newer.id]);
    void older;
  });
});
