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
import { showTab, toScreen } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
  // the finished pictures, which these are about
  await showTab("最近の棚");
}

/** The cells of the pictures finished lately, by what they tell of themselves. */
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
  await toScreen("加工");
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
    expect(shelf()[2]).toContain("描画");
    expect(
      [...document.querySelectorAll("[data-region=finals] .mark")].map(
        (mark) => mark.textContent,
      ),
      "told in words, not by colour alone, an edit with the model it was made with",
    ).toEqual(["取り込み", "加工・Many Edit"]);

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

    // dropped while the candidates are shown, the finished pictures are, where it comes
    await showTab("候補フィード");
    await fireEvent.drop(window, {
      dataTransfer: {
        types: ["Files"],
        files: [picture("cliff.webp", "image/webp")],
      },
    });
    expect(
      screen
        .getByRole("tab", { name: "最近の棚" })
        .getAttribute("aria-selected"),
    ).toBe("true");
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

    // from the viewer, by a
    await fireEvent.click(cell(second.id));
    const viewer = await screen.findByRole("dialog", { name: /^取り込み/ });
    await fireEvent.keyDown(
      within(viewer).getByRole("button", { name: "原寸" }),
      {
        key: "a",
      },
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
      within(picker).getByRole("button", {
        name: `加工・Many Edit ${third.id}`,
      }),
    );
    expect(inputs()).toEqual([String(first.id), String(third.id)]);
    expect(
      within(picker)
        .getByRole("button", { name: `加工・Many Edit ${third.id}（2枚目）` })
        .getAttribute("aria-pressed"),
    ).toBe("true");
  });

  it("keeps one stop of the keys for each picture, whose keys move it, take it off and name it, and never drops the keys", async () => {
    const desk = new FakeDesk();
    const [a, b, c] = [
      desk.shelved("gacha"),
      desk.shelved("gacha"),
      desk.shelved("gacha"),
    ];
    await opened(desk);
    await toEdits();
    await fireEvent.change(screen.getByLabelText("加工のモデル"), {
      target: { value: "many-edit" },
    });
    edit.add(a.id);
    edit.add(b.id);
    await waitFor(() => expect(inputs()).toHaveLength(2));
    const stops = [
      ...document.querySelectorAll<HTMLElement>("[data-input] *"),
    ].filter((element) => element.tabIndex >= 0);
    expect(stops.map((one) => one.getAttribute("aria-label"))).toEqual([
      "1枚目の絵",
      "2枚目の絵",
    ]);
    const picture = (n: number) =>
      screen.getByRole("img", { name: `${n}枚目の絵` });
    picture(1).focus();
    await fireEvent.keyDown(picture(1), { key: "ArrowRight", shiftKey: true });
    expect(inputs()).toEqual([String(b.id), String(a.id)]);
    await waitFor(() => expect(document.activeElement).toBe(picture(2)));
    await fireEvent.keyDown(picture(2), { key: "H", shiftKey: true });
    expect(inputs()).toEqual([String(a.id), String(b.id)]);
    await waitFor(() => expect(document.activeElement).toBe(picture(1)));
    // the buttons, for the mouse, leave the keys on the picture as well
    await fireEvent.click(screen.getByRole("button", { name: "1枚目を後へ" }));
    await waitFor(() => expect(document.activeElement).toBe(picture(2)));
    await fireEvent.click(screen.getByRole("button", { name: "2枚目を外す" }));
    expect(inputs()).toEqual([String(b.id)]);
    await waitFor(() => expect(document.activeElement).toBe(picture(1)));
    edit.add(a.id);
    await waitFor(() => expect(inputs()).toHaveLength(2));
    picture(2).focus();
    await fireEvent.keyDown(picture(2), { key: "Delete" });
    expect(inputs()).toEqual([String(b.id)]);
    await waitFor(() => expect(document.activeElement).toBe(picture(1)));
    // Enter names it in the instruction, where the keys go on
    await fireEvent.keyDown(picture(1), { key: "Enter" });
    const instruction = screen.getByLabelText("指示") as HTMLTextAreaElement;
    expect(instruction.value).toBe("<Picture 1>");
    expect(document.activeElement).toBe(instruction);
    // the last taken off: the keys go to the button that picks from the shelf
    picture(1).focus();
    await fireEvent.keyDown(picture(1), { key: "Backspace" });
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("棚から選ぶ"),
    );

    // the shelf is moved through by the keys of the cells, and closing goes back to its button
    await fireEvent.click(screen.getByRole("button", { name: "棚から選ぶ" }));
    const picker = await screen.findByRole("dialog", { name: "棚から選ぶ" });
    const names = () => document.activeElement?.getAttribute("aria-label");
    await waitFor(() => expect(names()).toBe(`描画 ${c.id}`));
    await fireEvent.keyDown(document.activeElement!, { key: "l" });
    expect(names()).toBe(`描画 ${b.id}`);
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    expect(names()).toBe(`描画 ${a.id}`);
    await fireEvent.keyDown(document.activeElement!, { key: "h" });
    expect(names()).toBe(`描画 ${b.id}`);
    expect(
      [...picker.querySelectorAll<HTMLElement>(".grid button")].filter(
        (one) => one.tabIndex >= 0,
      ),
      "one stop for the grid",
    ).toHaveLength(1);
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("棚から選ぶ"),
    );
  });

  it("waits for an instruction, saying so by the button, and not for pictures", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await toEdits();
    const ask = screen.getByRole("button", {
      name: "加工する",
    }) as HTMLButtonElement;
    expect(ask.disabled).toBe(true);
    expect(ask.classList.contains("primary")).toBe(true);
    expect(screen.getByText("指示を書くと加工できます")).toBeTruthy();
    await fireEvent.input(screen.getByLabelText("指示"), {
      target: { value: "a lighthouse at night" },
    });
    expect(ask.disabled, "no picture is needed").toBe(false);
    expect(screen.queryByText("指示を書くと加工できます")).toBeNull();
  });

  it("lets a picture deleted from the shelf go from the pictures", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    await opened(desk);
    await toEdits();
    edit.add(a.id);
    edit.add(b.id);
    await fireEvent.click(cell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^描画/ });
    await fireEvent.click(within(viewer).getByRole("button", { name: "削除" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(inputs()).toEqual([String(b.id)]));
  });

  it("puts the keys in the instruction by i on the edits, also after the gachas were shown", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    await toEdits();
    cell(a.id).focus();
    await fireEvent.keyDown(cell(a.id), { key: "i" });
    expect(document.activeElement).toBe(screen.getByLabelText("指示"));
  });

  it("asks for the edit, whose pictures wait on the shelf, and tells why one is refused", async () => {
    const desk = new FakeDesk();
    const source = desk.shelved("gacha");
    const waiting = desk.shelved("gacha", { state: "waiting" });
    await opened(desk);
    await toEdits();
    edit.add(source.id);
    // asked for while the candidates are shown, the shelf is, where its pictures come
    await showTab("候補フィード");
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
        .getByRole("radio", { name: "加工" })
        .getAttribute("aria-checked"),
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
    await toScreen("棚");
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

  it("supports Ideogram 4.6 options, image 1 tag insertion, multi-model comparison, and v0.47 unavailable reasons", async () => {
    const desk = new FakeDesk();
    const pic = desk.shelved("gacha");
    desk.extraModels = [
      {
        id: "ideogram-4.6-realism",
        family: "ideogram-4.6",
        name: "Ideogram 4.6 Realism",
        available: true,
        missing: [],
        magic_prompt: true,
        recommended: {
          width: 1024,
          height: 1024,
          steps: 12,
          cfg: 1,
          sampler: "euler",
          scheduler: "simple",
        },
        gacha: { cut: 0.4 },
        pictures: 10,
      },
      {
        id: "ideogram-4.6-realism-turbotime",
        family: "ideogram-4.6",
        name: "Ideogram 4.6 Realism TurboTime",
        available: true,
        missing: [],
        magic_prompt: true,
        recommended: {
          width: 1024,
          height: 1024,
          steps: 4,
          cfg: 1,
          sampler: "euler",
          scheduler: "simple",
        },
        gacha: { cut: 0.4 },
        pictures: 10,
      },
      {
        id: "ideogram-4.6-v047",
        family: "ideogram-4.6",
        name: "Ideogram 4.6 Old ComfyUI",
        available: false,
        missing: [],
        missing_nodes: ["Ideogram4Scheduler (alpha)", "Ideogram46Snapback"],
        magic_prompt: false,
        recommended: {
          width: 1024,
          height: 1024,
          steps: 12,
          cfg: 1,
          sampler: "euler",
          scheduler: "simple",
        },
        gacha: { cut: 0.4 },
        pictures: 10,
      },
    ];
    await opened(desk);
    await toEdits();

    const select = screen.getByLabelText("加工のモデル") as HTMLSelectElement;
    // Unavailable v0.47 model shows clear reason in option and details fold
    const v047Option = [...select.options].find(
      (opt) => opt.value === "ideogram-4.6-v047",
    )!;
    expect(v047Option.disabled).toBe(true);
    expect(v047Option.textContent).toContain("ComfyUI v0.48以降が必要");
    const unavailableFold = document.querySelector<HTMLDetailsElement>(
      '[data-fold="unavailable-edit-models"]',
    )!;
    expect(unavailableFold).toBeTruthy();
    expect(unavailableFold.textContent).toContain("Ideogram46Snapback");

    // Select Ideogram 4.6 Realism and add a reference image
    await fireEvent.change(select, {
      target: { value: "ideogram-4.6-realism" },
    });
    edit.add(pic.id);
    await waitFor(() => expect(inputs()).toEqual([String(pic.id)]));

    // Picture tag button inserts `image 1` for Ideogram 4.6
    await fireEvent.click(
      screen.getByRole("button", { name: "指示に1枚目の札を入れる" }),
    );
    const promptField = screen.getByLabelText("指示") as HTMLTextAreaElement;
    expect(promptField.value).toBe("image 1");
    await fireEvent.input(promptField, {
      target: { value: "image 1の空を夕焼けにして" },
    });

    // Ideogram 4.6 options fold is collapsed by default and toggles Magic Prompt / Snapback
    const ideogramFold = document.querySelector<HTMLDetailsElement>(
      '[data-fold="ideogram-options"]',
    )!;
    expect(ideogramFold).toBeTruthy();
    expect(ideogramFold.open).toBe(false);
    const magicCheckbox = within(ideogramFold).getByLabelText(
      /Magic Prompt/,
    ) as HTMLInputElement;
    const snapbackCheckbox = within(ideogramFold).getByLabelText(
      /Snapback/,
    ) as HTMLInputElement;
    expect(magicCheckbox.checked).toBe(true);
    expect(snapbackCheckbox.checked).toBe(true);

    // Turn Snapback OFF and compare with TurboTime via ほかのモデルにも頼む
    await fireEvent.click(snapbackCheckbox);
    expect(ideogramFold.querySelector("summary")?.textContent).toContain(
      "Snapback オフ",
    );
    const turboCheckbox = screen.getByLabelText(
      /Ideogram 4\.6 Realism TurboTime/,
    ) as HTMLInputElement;
    await fireEvent.click(turboCheckbox);

    await fireEvent.click(
      screen.getByRole("button", { name: "加工する（2モデル）" }),
    );
    await waitFor(() => expect(desk.editRequests).toHaveLength(1));
    expect(desk.editRequests[0]).toMatchObject({
      path: "/api/edits/many",
      body: {
        models: ["ideogram-4.6-realism", "ideogram-4.6-realism-turbotime"],
        inputs: [pic.id],
        prompt: "image 1の空を夕焼けにして",
        snapback: false,
      },
    });
    expect(desk.editRequests[0].body).not.toHaveProperty("magic_prompt");
  });
});
