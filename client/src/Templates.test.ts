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
import type { Run } from "./lib/api";
import { applying } from "./lib/applying.svelte";
import { dictionary } from "./lib/dictionary.svelte";
import { form } from "./lib/draft.svelte";
import { edit } from "./lib/edit.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { loras } from "./lib/loras.svelte";
import { go } from "./lib/router.svelte";
import { selection } from "./lib/selection.svelte";
import { handOn } from "./viewing";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
}

async function toTemplates() {
  go("templates");
  await screen.findByRole("heading", { name: "型と流れ" });
  await waitFor(() => expect(screen.queryByText("読み込み中…")).toBeNull());
}

/** Shows the part of the screen the tab `name` is of, and returns it. */
async function part(name: "型" | "流れ" | "実行履歴"): Promise<HTMLElement> {
  await fireEvent.click(screen.getByRole("tab", { name }));
  return screen.getByRole("tabpanel", { name });
}

async function fill(label: string, value: string) {
  await fireEvent.input(screen.getByLabelText(label), { target: { value } });
}

describe("the templates and the flows", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    edit.draft = { model: null, inputs: [], prompt: "", count: 2, seed: null };
    edit.note = null;
    selection.stop();
    applying.told = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    applying.asked = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("keep what the edit holds as a template, its pictures after the first as references", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("import")];
    edit.draft = {
      model: "many-edit",
      inputs: [a.id, b.id],
      prompt: "make <Picture 1> an evening scene",
      count: 3,
      seed: null,
    };
    await opened(desk);
    go("edit");
    await screen.findByRole("form", { name: "加工" });
    await fireEvent.click(screen.getByRole("button", { name: "型として保存" }));
    const dialog = await screen.findByRole("dialog", { name: "新しい型" });
    expect(
      (within(dialog).getByLabelText("指示") as HTMLTextAreaElement).value,
    ).toBe("make <Picture 1> an evening scene");
    expect(
      within(dialog).getByRole("img", { name: "2枚目の絵" }),
      "the first is the one it is applied to",
    ).toBeTruthy();
    expect(within(dialog).queryByRole("img", { name: "1枚目の絵" })).toBeNull();
    expect(
      (within(dialog).getByLabelText("枚数") as HTMLInputElement).value,
    ).toBe("3");
    await fill("名前", "Evening");
    // kept by the button at the dialog's foot, outside what scrolls
    await fireEvent.click(within(dialog).getByRole("button", { name: "保存" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.sent.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/templates",
      body: {
        name: "Evening",
        model: "many-edit",
        prompt: "make <Picture 1> an evening scene",
        references: [b.id],
        count: 3,
      },
    });
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("型として保存"),
    );
  });

  it("are kept, changed and let go of on their own screen, a template a flow takes refused with the flow named", async () => {
    const desk = new FakeDesk();
    const used = desk.template({ name: "Evening" });
    desk.flow("Evening then cut", [used.id]);
    await opened(desk);
    await toTemplates();
    expect(window.location.pathname).toBe("/templates");
    expect(document.title).toBe("型と流れ - image-desk");
    const templates = await part("型");
    expect(templates.textContent).toContain("Many Edit・make it evening");

    // a tool as a template; a name another has is refused
    await fireEvent.click(screen.getByRole("button", { name: "新しい型" }));
    const dialog = await screen.findByRole("dialog", { name: "新しい型" });
    await fill("名前", "Evening");
    await fireEvent.click(within(dialog).getByLabelText("道具"));
    expect(within(dialog).queryByLabelText("指示")).toBeNull();
    await fireEvent.change(
      within(dialog).getByLabelText("道具", { selector: "select" }),
      {
        target: { value: "sample-cut" },
      },
    );
    await fireEvent.submit(dialog.querySelector("form")!);
    expect(
      await within(dialog).findByText(
        "同じ名前の型があります。別の名前にしてください",
      ),
    ).toBeTruthy();
    await fill("名前", "Cut");
    await fireEvent.submit(dialog.querySelector("form")!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.sent.at(-1)?.body).toEqual({
      name: "Cut",
      tool: "cutout",
      tool_id: "sample-cut",
    });
    await waitFor(() =>
      expect(templates.textContent).toContain("背景の切り抜き（道具）"),
    );

    // the template a flow takes stays, and why is told
    await fireEvent.click(
      screen.getByRole("button", { name: "型「Evening」を消す" }),
    );
    const confirm = await screen.findByRole("dialog", { name: "型を消す" });
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "消す" }),
    );
    expect((await screen.findByRole("alert")).textContent?.trim()).toBe(
      "流れ「Evening then cut」が使っているので、型「Evening」は消せません。流れから外すと消せます",
    );
    expect(desk.templates.map((one) => one.name)).toContain("Evening");
  });

  it("show the templates, the flows and the runs one at a time, what makes a new one with them, and the part shown again on the next visit", async () => {
    const desk = new FakeDesk();
    const evening = desk.template({ name: "Evening" });
    desk.flow("Evening twice", [evening.id, evening.id]);
    await opened(desk);
    await toTemplates();
    const tabs = () =>
      screen
        .getAllByRole("tab")
        .map((tab) => [tab.textContent, tab.getAttribute("aria-selected")]);
    expect(tabs()).toEqual([
      ["型", "true"],
      ["流れ", "false"],
      ["実行履歴", "false"],
    ]);
    // the templates alone, with what makes a new one: the one filled button of the screen
    const shown = screen.getByRole("tabpanel", { name: "型" });
    expect(shown.querySelectorAll("[data-template]")).toHaveLength(1);
    expect(document.querySelector("[data-flow], [data-run]")).toBeNull();
    const filled = () =>
      [...document.querySelectorAll(".btn.primary")].map((one) =>
        one.textContent?.trim(),
      );
    expect(filled()).toEqual(["新しい型"]);

    // → goes on to the flows, and to the runs, which nothing is made from here
    screen.getByRole("tab", { name: "型" }).focus();
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    expect(document.activeElement).toBe(
      screen.getByRole("tab", { name: "流れ" }),
    );
    expect(
      screen.getByRole("tabpanel", { name: "流れ" }).textContent,
    ).toContain("Evening → Evening");
    expect(document.querySelector("[data-template], [data-run]")).toBeNull();
    expect(filled()).toEqual(["新しい流れ"]);
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    expect(
      screen.getByRole("tabpanel", { name: "実行履歴" }).textContent,
    ).toContain("まだ通していません");
    expect(filled()).toEqual([]);

    // the part shown is the one of the next visit
    go("gacha");
    await toTemplates();
    expect(
      screen
        .getByRole("tab", { name: "実行履歴" })
        .getAttribute("aria-selected"),
    ).toBe("true");
  });

  it("keep a flow of templates in their order, turned round by the keys", async () => {
    const desk = new FakeDesk();
    const evening = desk.template({ name: "Evening" });
    const cut = desk.template({
      name: "Cut",
      model: null,
      prompt: "",
      tool: "cutout",
    });
    await opened(desk);
    await toTemplates();
    const flows = await part("流れ");
    await fireEvent.click(screen.getByRole("button", { name: "新しい流れ" }));
    const dialog = await screen.findByRole("dialog", { name: "新しい流れ" });
    expect(within(dialog).getByText(/段ごとに1枚です/)).toBeTruthy();
    await fill("名前", "Cut then evening");
    await fireEvent.submit(dialog.querySelector("form")!);
    expect(within(dialog).getByText("段を1つ以上足してください")).toBeTruthy();
    const adding = within(dialog).getByLabelText("足す型");
    await fireEvent.change(adding, { target: { value: String(evening.id) } });
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "段を足す" }),
    );
    await fireEvent.change(adding, { target: { value: String(cut.id) } });
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "段を足す" }),
    );
    const second = within(dialog).getByRole("group", { name: "2段目: Cut" });
    second.focus();
    await fireEvent.keyDown(second, { key: "ArrowUp", shiftKey: true });
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe(
        "1段目: Cut",
      ),
    );
    await fireEvent.submit(dialog.querySelector("form")!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.sent.at(-1)?.body).toEqual({
      name: "Cut then evening",
      steps: [cut.id, evening.id],
    });
    await waitFor(() => expect(flows.textContent).toContain("Cut → Evening"));
  });

  it("are applied to a picture from its viewer, a flow followed step by step on the screen and cancelled", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    const evening = desk.template({ name: "Evening", count: 2 });
    const cut = desk.template({
      name: "Cut",
      model: null,
      prompt: "",
      tool: "cutout",
    });
    desk.flow("Evening then cut", [evening.id, cut.id]);
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    await fireEvent.click(
      document.querySelector<HTMLElement>(
        `.shelf-screen [data-cell][data-id="${a.id}"]`,
      )!,
    );
    const viewer = await screen.findByRole("dialog", { name: /^描画/ });
    await handOn(viewer, "型・流れを当てる…");
    const chooser = await screen.findByRole("dialog", {
      name: "型・流れを当てる",
    });
    expect(within(chooser).getByText(/流れの段は1枚ずつ作ります/)).toBeTruthy();
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("data-template")).toBe(
        String(cut.id),
      ),
    );
    // gone through by ↑ ↓ and j k, as listed
    const listed = [
      ...chooser.querySelectorAll<HTMLElement>("[data-template], [data-flow]"),
    ];
    const at = () => listed.indexOf(document.activeElement as HTMLElement);
    const from = at();
    await fireEvent.keyDown(document.activeElement!, { key: "j" });
    expect(at()).toBe(Math.min(from + 1, listed.length - 1));
    await fireEvent.keyDown(document.activeElement!, { key: "k" });
    expect(at()).toBe(from);
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(at()).toBe(Math.min(from + 1, listed.length - 1));
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
    expect(at()).toBe(from);
    await fireEvent.click(
      within(chooser).getByRole("button", { name: /^Evening Many Edit/ }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "型・流れを当てる" }),
      ).toBeNull(),
    );
    expect(desk.sent.at(-1)).toMatchObject({
      path: `/api/templates/${evening.id}/apply`,
      body: { picture: a.id },
    });
    expect(
      await within(viewer).findByText(
        "型「Evening」を当てました（1枚に）。できた絵は棚に並びます",
      ),
    ).toBeTruthy();
    expect(
      desk.finals.filter((one) => one.recipe?.inputs?.[0] === a.id),
      "the template makes its count",
    ).toHaveLength(2);

    // a flow, from the same viewer
    await handOn(viewer, "型・流れを当てる…");
    const again = await screen.findByRole("dialog", {
      name: "型・流れを当てる",
    });
    await fireEvent.click(
      await within(again).findByRole("button", { name: /^Evening then cut/ }),
    );
    expect(
      await within(viewer).findByText(
        "流れ「Evening then cut」を始めました（1枚から）。進み具合は「型と流れ」に出ます",
      ),
    ).toBeTruthy();
    await fireEvent.keyDown(viewer, { key: "Escape" });

    await toTemplates();
    const runs = await part("実行履歴");
    const run = runs.querySelector<HTMLElement>("[data-run]")!;
    expect(run.textContent?.replace(/\s+/g, " ")).toContain(
      "Evening then cut進行中・0/2段",
    );
    expect(
      [...run.querySelectorAll(".step-name")].map((one) => one.textContent),
    ).toEqual(["元の絵", "1. Evening・待機中", "2. Cut・前の段待ち"]);

    // the first step made its picture, and the second one is drawn from it
    desk.runs[0].steps[0] = {
      ...desk.runs[0].steps[0],
      state: "done",
      picture: desk.finals[0].id,
    };
    desk.runs[0].steps[1].state = "running";
    desk.bump();
    await waitFor(() => expect(run.textContent).toContain("進行中・1/2段"));
    expect(
      run
        .querySelector("[aria-label='1段目の絵を開く'] img")
        ?.getAttribute("src"),
    ).toBe(`/api/finals/${desk.finals[0].id}/small`);
    await fireEvent.click(
      within(run).getByRole("button", {
        name: "流れ「Evening then cut」を取り消す",
      }),
    );
    await waitFor(() => expect(run.textContent).toContain("取り消し・1/2段"));
    expect(within(run).queryByRole("button", { name: /取り消す/ })).toBeNull();
    // its button gone, the keys go on to the one in its place
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(run).getByRole("button", {
          name: "流れ「Evening then cut」の記録を消す",
        }),
      ),
    );
  });

  it("are applied to the pictures chosen on the shelf, the keys back on the shelf once the choosing is over", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    desk.template({ name: "Evening" });
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    await fireEvent.click(screen.getByRole("button", { name: "選ぶ" }));
    for (const id of [a.id, b.id]) {
      await fireEvent.click(
        document.querySelector<HTMLElement>(
          `.shelf-screen [data-cell][data-id="${id}"]`,
        )!,
      );
    }
    await handOn(
      screen.getByRole("group", { name: "選んだ絵" }),
      "型・流れを当てる…",
    );
    const chooser = await screen.findByRole("dialog", {
      name: "型・流れを当てる",
    });
    const evening = await within(chooser).findByRole("button", {
      name: /^Evening/,
    });
    evening.focus();
    await fireEvent.click(evening);
    await waitFor(() => expect(selection.on).toBe(false));
    await waitFor(() =>
      expect(
        document.activeElement?.closest(".shelf-screen [data-cell]"),
      ).toBeTruthy(),
    );
  });

  it("keep the record of a run as it ended, a picture deleted since told so, and let it go", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    const made = desk.shelved("edit");
    const evening = desk.template({ name: "Evening" });
    const cut = desk.template({
      name: "Cut",
      model: null,
      prompt: "",
      tool: "cutout",
    });
    const step = (
      template: number,
      name: string,
      state: Run["steps"][number]["state"],
      picture: number | null,
    ) => ({
      template,
      name,
      does: "edit" as const,
      model: "many-edit",
      edit: null,
      picture,
      picture_deleted: false,
      state,
    });
    desk.runs = [
      {
        id: 2,
        flow: 1,
        name: "Evening then cut",
        picture: a.id,
        picture_deleted: false,
        state: "cancelled",
        error: null,
        steps: [
          step(evening.id, "Evening", "cancelled", null),
          step(cut.id, "Cut", "skipped", null),
        ],
        created: 2,
        updated: 2,
      },
      {
        id: 1,
        flow: 1,
        name: "Evening only",
        picture: a.id,
        picture_deleted: false,
        state: "done",
        error: null,
        steps: [step(evening.id, "Evening", "done", made.id)],
        created: 1,
        updated: 1,
      },
    ];
    // the picture the run made is deleted from the shelf since
    desk.finals = desk.finals.filter((one) => one.id !== made.id);
    await opened(desk);
    await toTemplates();
    const [cancelled, done] = [
      ...(await part("実行履歴")).querySelectorAll<HTMLElement>("[data-run]"),
    ];
    // a step the run stopped before was never asked for
    expect(
      [...cancelled.querySelectorAll(".step-name")].map(
        (one) => one.textContent,
      ),
    ).toEqual(["元の絵", "1. Evening・取り消し", "2. Cut・頼んでいない"]);
    // the picture deleted is told so, and not opened
    expect(done.textContent).toContain("完了・1/1段");
    expect(
      within(done).getByRole("img", { name: "1段目の絵（消した絵）" }),
    ).toBeTruthy();
    expect(
      within(done).queryByRole("button", { name: "1段目の絵を開く" }),
    ).toBeNull();
    // the one still there is opened
    await fireEvent.click(
      within(done).getByRole("button", { name: "元の絵を開く" }),
    );
    const viewer = await screen.findByRole("dialog", { name: /^描画/ });
    await fireEvent.keyDown(viewer, { key: "Escape" });

    // the record let go of, the pictures staying
    await fireEvent.click(
      within(done).getByRole("button", {
        name: "流れ「Evening only」の記録を消す",
      }),
    );
    const asked = await screen.findByRole("dialog", { name: "記録を消す" });
    expect(asked.textContent).toContain(
      "消すのは記録だけで、できた絵は棚に残ります",
    );
    await fireEvent.click(
      within(asked).getByRole("button", { name: "記録を消す" }),
    );
    await waitFor(() => expect(done.isConnected).toBe(false));
    expect(
      desk.sent.filter((one) => one.method === "DELETE").map((one) => one.path),
    ).toEqual(["/api/runs/1"]);
    expect(desk.finals.some((one) => one.id === a.id)).toBe(true);
    // the keys on the record left
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(cancelled).getByRole("button", {
          name: "流れ「Evening then cut」の記録を消す",
        }),
      ),
    );
  });

  it("tell where a run stopped and why", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    const evening = desk.template({ name: "Evening" });
    desk.flow("Evening", [evening.id]);
    desk.runs = [
      {
        id: 1,
        flow: 1,
        name: "Evening",
        picture: a.id,
        picture_deleted: false,
        state: "failed",
        error: "step 1 (Evening): ComfyUI refused the prompt",
        steps: [
          {
            template: evening.id,
            name: "Evening",
            does: "edit",
            model: "many-edit",
            edit: 9,
            picture: null,
            picture_deleted: false,
            state: "failed",
          },
        ],
        created: 1,
        updated: 1,
      },
    ];
    await opened(desk);
    await toTemplates();
    const run = (await part("実行履歴")).querySelector<HTMLElement>(
      "[data-run]",
    )!;
    expect(run.textContent).toContain("失敗・0/1段");
    expect(run.textContent).toContain(
      "止まりました: step 1 (Evening): ComfyUI refused the prompt",
    );
    expect(
      run.querySelector("[data-step-state='failed']")?.textContent,
    ).toContain("1. Evening・失敗");
  });

  it("ask one edit of several models at once, as many pictures as the one that takes fewest", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    edit.draft = {
      model: "many-edit",
      inputs: [a.id],
      prompt: "make it night",
      count: 1,
      seed: null,
    };
    await opened(desk);
    go("edit");
    await screen.findByRole("form", { name: "加工" });
    await waitFor(() => expect(edit.limit).toBe(16));
    await fireEvent.click(screen.getByText("ほかのモデルにも頼む"));
    await fireEvent.click(screen.getByLabelText(/^Two Edit/));
    expect(edit.limit).toBe(2);
    expect(screen.getByText("入力の絵").textContent).toContain("1/2");
    await fireEvent.click(
      screen.getByRole("button", { name: "加工する（2モデル）" }),
    );
    await waitFor(() =>
      expect(desk.sent.at(-1)).toMatchObject({
        path: "/api/edits/many",
        body: {
          models: ["many-edit", "two-edit"],
          inputs: [a.id],
          prompt: "make it night",
          count: 1,
        },
      }),
    );
  });

  it("turn an instruction into English on the edits alone, the undo taking it back", async () => {
    const desk = new FakeDesk();
    desk.llm = true;
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });
    expect(
      screen.queryByRole("button", { name: "英語の指示に" }),
      "not for a gacha's prompt",
    ).toBeNull();
    go("edit");
    await screen.findByRole("form", { name: "加工" });
    const instruction = screen.getByLabelText("指示") as HTMLTextAreaElement;
    await fireEvent.input(instruction, { target: { value: "夕方にして" } });
    await fireEvent.click(screen.getByRole("button", { name: "英語の指示に" }));
    await waitFor(() =>
      expect(instruction.value).toBe("Make <Picture 1> look like 夕方にして."),
    );
    expect(desk.sent.at(-1)?.body).toEqual({
      text: "夕方にして",
      to: "instruction",
    });
  });
});
