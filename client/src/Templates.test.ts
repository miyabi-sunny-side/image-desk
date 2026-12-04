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

function section(name: string): HTMLElement {
  return screen.getByRole("heading", { name }).closest("section")!;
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
    await fireEvent.submit(dialog.querySelector("form")!);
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
    expect(section("型").textContent).toContain("Many Edit・make it evening");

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
      expect(section("型").textContent).toContain("背景の切り抜き（道具）"),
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
    await waitFor(() =>
      expect(section("流れ").textContent).toContain("Cut → Evening"),
    );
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
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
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
    const runs = section("通した流れ");
    const run = runs.querySelector<HTMLElement>("[data-run]")!;
    expect(run.textContent?.replace(/\s+/g, " ")).toContain(
      "Evening then cut 進行中・0/2段",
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
    expect(run.querySelector("img[alt='1段目の絵']")?.getAttribute("src")).toBe(
      `/api/finals/${desk.finals[0].id}/small`,
    );
    await fireEvent.click(
      within(run).getByRole("button", {
        name: "流れ「Evening then cut」を取り消す",
      }),
    );
    await waitFor(() => expect(run.textContent).toContain("取り消し・1/2段"));
    expect(within(run).queryByRole("button", { name: /取り消す/ })).toBeNull();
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
            state: "failed",
          },
        ],
        created: 1,
        updated: 1,
      },
    ];
    await opened(desk);
    await toTemplates();
    const run = section("通した流れ").querySelector<HTMLElement>("[data-run]")!;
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
