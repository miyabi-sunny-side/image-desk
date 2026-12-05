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
import { handOn } from "./viewing";
import { bundling } from "./lib/bundling.svelte";
import { dictionary } from "./lib/dictionary.svelte";
import { form } from "./lib/draft.svelte";
import { edit } from "./lib/edit.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { loras } from "./lib/loras.svelte";
import { panels } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";
import { selection } from "./lib/selection.svelte";
import { toScreen } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
}

/** The characters listed on their screen: name, then what is told of it. */
function listed(): string[] {
  return [...document.querySelectorAll("[data-character] .text")].map(
    (text) => text.textContent?.replace(/\s+/g, " ").trim() ?? "",
  );
}

/** The pictures of the character being edited, by id and role, in their order. */
function bundle(): string[] {
  return [...document.querySelectorAll<HTMLElement>("[data-picture]")].map(
    (row) =>
      `${row.dataset.picture}:${row.querySelector<HTMLInputElement>("[data-role]")?.value ?? ""}`,
  );
}

function shelfCell(id: number): HTMLElement {
  return document.querySelector<HTMLElement>(
    `.shelf-screen [data-cell][data-id="${id}"]`,
  )!;
}

async function type(area: HTMLTextAreaElement, text: string) {
  area.focus();
  area.value = text;
  area.setSelectionRange(text.length, text.length);
  await fireEvent.input(area, { inputType: "insertText" });
}

/** The candidates of the prompt open. */
function candidates(): HTMLElement[] {
  return within(screen.getByRole("listbox")).getAllByRole("option");
}

async function fill(label: string, value: string) {
  await fireEvent.input(screen.getByLabelText(label), { target: { value } });
}

describe("the characters", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
    edit.draft = { model: null, inputs: [], prompt: "", count: 2, seed: null };
    edit.note = null;
    selection.stop();
    bundling.told = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    panels.history = false;
    bundling.asked = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("are listed on a screen of their own from the menu, kept, changed and let go of there", async () => {
    const desk = new FakeDesk();
    const front = desk.shelved("gacha");
    const whole = desk.shelved("import");
    await opened(desk);
    await toScreen("キャラクター");
    expect(router.screen).toBe("characters");
    expect(window.location.pathname).toBe("/characters");
    expect(
      await screen.findByText(/キャラクターはまだありません/),
    ).toBeTruthy();

    await fireEvent.click(
      screen.getByRole("button", { name: "新しいキャラクター" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "新しいキャラクター",
    });
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByLabelText("名前")),
    );
    expect(
      within(dialog).queryByLabelText(/voice/i),
      "the voice is not image-desk's",
    ).toBeNull();
    await fill("名前", "Sample Robot");
    await fill("読み（かな・任意）", "さんぷる");
    await fill("メモ", "a friendly robot");
    await fireEvent.submit(dialog.querySelector("form")!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.characters[0]).toMatchObject({
      name: "Sample Robot",
      reading: "さんぷる",
      memo: "a friendly robot",
      pictures: [],
    });
    await waitFor(() =>
      expect(listed()).toEqual([
        expect.stringMatching(/^Sample Robotさんぷる 0枚 .* a friendly robot$/),
      ]),
    );
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe(
        "「Sample Robot」を変える",
      ),
    );

    // changed: its name, its reading let go of, and pictures of the shelf added
    await fireEvent.click(
      screen.getByRole("button", { name: "「Sample Robot」を変える" }),
    );
    const change = await screen.findByRole("dialog", {
      name: "キャラクターを変える",
    });
    expect((screen.getByLabelText("名前") as HTMLInputElement).value).toBe(
      "Sample Robot",
    );
    await fill("名前", "Sample Bot");
    await fill("読み（かな・任意）", "");
    await fireEvent.click(
      within(change).getByRole("button", { name: "棚から選ぶ" }),
    );
    const picker = await screen.findByRole("dialog", { name: "棚から選ぶ" });
    await fireEvent.click(
      within(picker).getByRole("button", { name: `取り込み ${whole.id}` }),
    );
    await fireEvent.click(
      within(picker).getByRole("button", { name: `本番 ${front.id}` }),
    );
    expect(
      within(picker)
        .getByRole("button", { name: /^本番/ })
        .getAttribute("aria-label"),
    ).toBe(`本番 ${front.id}（2枚目）`);
    await fireEvent.click(
      within(picker).getAllByRole("button", { name: "閉じる" }).at(-1)!,
    );
    expect(bundle()).toEqual([`${whole.id}:`, `${front.id}:`]);
    await fireEvent.submit(change.querySelector("form")!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.sent.at(-1)).toMatchObject({
      method: "PATCH",
      body: {
        name: "Sample Bot",
        reading: "",
        pictures: [
          { id: whole.id, role: "" },
          { id: front.id, role: "" },
        ],
      },
    });
    await waitFor(() => expect(listed()[0]).toMatch(/^Sample Bot 2枚 /));
    expect(
      document.querySelector("[data-character] img")?.getAttribute("src"),
      "the first picture tells it",
    ).toBe(`/api/finals/${whole.id}/small`);

    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe(
        "「Sample Bot」を変える",
      ),
    );

    // let go of, its pictures staying on the shelf
    await fireEvent.click(
      screen.getByRole("button", { name: "「Sample Bot」を消す" }),
    );
    const confirm = await screen.findByRole("dialog", {
      name: "キャラクターを消す",
    });
    expect(confirm.textContent).toContain("絵は棚に残ります");
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("キャンセル"),
    );
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "消す" }),
    );
    await waitFor(() => expect(desk.characters).toEqual([]));
    expect(desk.finals).toHaveLength(2);
    expect(
      await screen.findByText(/キャラクターはまだありません/),
    ).toBeTruthy();
  });

  it("refuses a name another character has, told apart neither by case nor by spaces and _", async () => {
    const desk = new FakeDesk();
    desk.character({ name: "Sample One" });
    await opened(desk);
    go("characters");
    await fireEvent.click(
      await screen.findByRole("button", { name: "新しいキャラクター" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "新しいキャラクター",
    });
    await fireEvent.submit(dialog.querySelector("form")!);
    expect(within(dialog).getByText("名前を書いてください")).toBeTruthy();

    await fill("名前", "sample_one");
    await fireEvent.submit(dialog.querySelector("form")!);
    expect(
      await within(dialog).findByText(/同じ名前のキャラクターがあります/),
    ).toBeTruthy();
    expect(screen.getByLabelText("名前").getAttribute("aria-invalid")).toBe(
      "true",
    );
    expect(document.activeElement).toBe(screen.getByLabelText("名前"));
    expect(desk.characters).toHaveLength(1);

    await fill("名前", "Sample Two");
    await fill("読み（かな・任意）", "sample");
    await fireEvent.submit(dialog.querySelector("form")!);
    expect(
      await within(dialog).findByText("読みはかなで書いてください"),
    ).toBeTruthy();
  });

  it("are made of pictures chosen on the shelf, in the order chosen, each with its role, turned round by the buttons and the keys", async () => {
    const desk = new FakeDesk();
    const [a, b, c] = [
      desk.shelved("gacha"),
      desk.shelved("edit"),
      desk.shelved("import"),
    ];
    const waiting = desk.shelved("gacha", { state: "waiting" });
    await opened(desk);
    await toScreen("棚");
    await screen.findByRole("heading", { name: "棚" });
    expect(
      screen.queryByRole("group", { name: "選んだ絵" }),
      "nothing is chosen at first",
    ).toBeNull();

    // x chooses the picture the keys are on, and begins choosing
    shelfCell(b.id).focus();
    await fireEvent.keyDown(shelfCell(b.id), { key: "x" });
    const chosen = screen.getByRole("group", { name: "選んだ絵" });
    expect(within(chosen).getByRole("status").textContent).toBe("1枚を選択");
    expect(shelfCell(b.id).getAttribute("aria-pressed")).toBe("true");
    // a press chooses while choosing, rather than opening
    await fireEvent.click(shelfCell(c.id));
    await fireEvent.click(shelfCell(a.id));
    await fireEvent.click(shelfCell(waiting.id));
    expect(screen.queryByRole("dialog"), "nothing opens").toBeNull();
    expect(within(chosen).getByRole("status").textContent).toBe("3枚を選択");
    expect(shelfCell(a.id).getAttribute("aria-label")).toContain(
      "（3番目に選択）",
    );
    expect(
      shelfCell(waiting.id).getAttribute("aria-pressed"),
      "one not drawn is not chosen",
    ).toBe("false");

    await handOn(chosen, "キャラクターにする");
    const dialog = await screen.findByRole("dialog", {
      name: "新しいキャラクター",
    });
    expect(bundle()).toEqual([`${b.id}:`, `${c.id}:`, `${a.id}:`]);
    expect(within(dialog).getByText("先頭から順に使います")).toBeTruthy();
    await fill("名前", "Sample Cat");
    await fill("1枚目の役割", "全身");
    await fill("3枚目の役割", "正面");

    // each picture is one stop of the keys, beside its role; its buttons are the mouse's
    const stops = [
      ...dialog.querySelectorAll<HTMLElement>("[data-picture] *"),
    ].filter((element) => element.tabIndex >= 0);
    expect(
      stops.map(
        (one) => one.getAttribute("aria-label") ?? one.getAttribute("alt"),
      ),
    ).toEqual([
      "1枚目の絵",
      "1枚目の役割",
      "2枚目の絵",
      "2枚目の役割",
      "3枚目の絵",
      "3枚目の役割",
    ]);

    // the third to the front, by a button and by the keys; the keys stay with it
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "3枚目を前へ" }),
    );
    expect(bundle()).toEqual([`${b.id}:全身`, `${a.id}:正面`, `${c.id}:`]);
    expect(document.activeElement?.getAttribute("alt")).toBe("2枚目の絵");
    await fireEvent.keyDown(document.activeElement!, {
      key: "ArrowUp",
      shiftKey: true,
    });
    expect(bundle()).toEqual([`${a.id}:正面`, `${b.id}:全身`, `${c.id}:`]);
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("alt")).toBe("1枚目の絵"),
    );
    await fireEvent.keyDown(document.activeElement!, {
      key: "J",
      shiftKey: true,
    });
    expect(bundle()).toEqual([`${b.id}:全身`, `${a.id}:正面`, `${c.id}:`]);
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("alt")).toBe("2枚目の絵"),
    );
    await fireEvent.keyDown(document.activeElement!, {
      key: "ArrowUp",
      shiftKey: true,
    });
    expect(bundle()).toEqual([`${a.id}:正面`, `${b.id}:全身`, `${c.id}:`]);
    // taken off by Delete: the keys go on to the one in its place, then the last
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("alt")).toBe("1枚目の絵"),
    );
    screen.getByAltText("3枚目の絵").focus();
    await fireEvent.keyDown(document.activeElement!, { key: "Delete" });
    expect(bundle()).toEqual([`${a.id}:正面`, `${b.id}:全身`]);
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("alt")).toBe("2枚目の絵"),
    );

    await fireEvent.submit(dialog.querySelector("form")!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.characters[0]).toMatchObject({
      name: "Sample Cat",
      pictures: [
        { id: a.id, role: "正面" },
        { id: b.id, role: "全身" },
      ],
    });
    expect(
      await screen.findByText("キャラクター「Sample Cat」を作りました（2枚）"),
    ).toBeTruthy();
    expect(
      screen.queryByRole("group", { name: "選んだ絵" }),
      "the choosing is over",
    ).toBeNull();
    expect(shelfCell(a.id).hasAttribute("aria-pressed")).toBe(false);
  });

  it("take pictures added from the shelf and from the viewer, after those they hold, each once", async () => {
    const desk = new FakeDesk();
    const [a, b, c] = [
      desk.shelved("gacha"),
      desk.shelved("gacha"),
      desk.shelved("gacha"),
    ];
    desk.character({ name: "Sample Dog" }, [a.id]);
    desk.character({ name: "Sample Bird" });
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    await fireEvent.click(screen.getByRole("button", { name: "選ぶ" }));
    expect(
      screen.getByRole("button", { name: "選ぶ" }).getAttribute("aria-pressed"),
    ).toBe("true");
    const chosen = screen.getByRole("group", { name: "選んだ絵" });
    await fireEvent.click(within(chosen).getByRole("button", { name: "使う" }));
    expect(
      within(chosen)
        .getByRole("button", { name: /^キャラクターへ足す/ })
        .getAttribute("aria-disabled"),
      "nothing chosen yet",
    ).toBe("true");
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await fireEvent.click(shelfCell(b.id));
    await fireEvent.click(shelfCell(a.id));
    await handOn(chosen, "キャラクターへ足す");
    const chooser = await screen.findByRole("dialog", {
      name: "キャラクターへ足す",
    });
    expect(
      (await within(chooser).findAllByRole("button", { name: /^Sample/ })).map(
        (one) => one.textContent?.replace(/\s+/g, " ").trim(),
      ),
    ).toEqual(["Sample Bird 0枚", "Sample Dog 1枚"]);
    await waitFor(() =>
      expect(
        document.activeElement?.textContent?.replace(/\s+/g, " ").trim(),
        "the keys are on the first, once listed",
      ).toBe("Sample Bird 0枚"),
    );
    await fireEvent.click(
      within(chooser).getByRole("button", { name: /Sample Dog/ }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(desk.characters[0]).toMatchObject({
      name: "Sample Dog",
      pictures: [{ id: a.id }, { id: b.id }],
    });
    expect(
      await screen.findByText(
        "「Sample Dog」へ1枚を足しました（1枚は入っていました）",
      ),
    ).toBeTruthy();
    expect(selection.on, "the choosing is over").toBe(false);

    // from the viewer of one
    await fireEvent.click(shelfCell(c.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    // pressed from the keys, which go back to the button of the choices
    await handOn(viewer, "キャラクターへ足す");
    const again = await screen.findByRole("dialog", {
      name: "キャラクターへ足す",
    });
    await fireEvent.click(
      await within(again).findByRole("button", { name: /Sample Dog/ }),
    );
    expect(
      await within(viewer).findByText("「Sample Dog」へ1枚を足しました"),
    ).toBeTruthy();
    expect(desk.characters[0].pictures.map((one) => one.id)).toEqual([
      a.id,
      b.id,
      c.id,
    ]);
    expect(
      document.activeElement?.textContent?.trim(),
      "the keys go back to the viewer",
    ).toBe("使う");

    // or to a new one, from the chooser
    await handOn(viewer, "キャラクターへ足す");
    const third = await screen.findByRole("dialog", {
      name: "キャラクターへ足す",
    });
    await fireEvent.click(
      within(third).getByRole("button", { name: "新しいキャラクターにする" }),
    );
    await screen.findByRole("dialog", { name: "新しいキャラクター" });
    expect(bundle()).toEqual([`${c.id}:`]);
  });

  it("stop being chosen on Escape, which leaves the keys on the shelf", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    shelfCell(a.id).focus();
    await fireEvent.keyDown(shelfCell(a.id), { key: "x" });
    expect(selection.ids).toEqual([a.id]);
    await fireEvent.keyDown(shelfCell(a.id), { key: "x" });
    expect(selection.ids, "x again lets it go").toEqual([]);
    expect(selection.on).toBe(true);
    await fireEvent.keyDown(shelfCell(a.id), { key: "Escape" });
    expect(selection.on).toBe(false);
    expect(screen.queryByRole("group", { name: "選んだ絵" })).toBeNull();
    expect(document.activeElement).toBe(shelfCell(a.id));
    // a press opens again
    await fireEvent.click(shelfCell(a.id));
    expect(await screen.findByRole("dialog", { name: /^本番/ })).toBeTruthy();
  });

  it("are offered by the candidates, marked, and write what the family of the model reads", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    desk.character({
      name: "Sample Robot",
      reading: "さんぷる",
      tags: "1other, robot, blue_eyes",
      description: "A small blue robot with round eyes.",
    });
    desk.sets = [{ id: 1, label: "Sample Set", reading: null, body: "sky" }];
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });
    const prompt = screen.getByLabelText("プロンプト") as HTMLTextAreaElement;
    await type(prompt, "sample");
    await waitFor(() =>
      expect(candidates().map((one) => one.dataset.kind)).toEqual([
        "set",
        "character",
      ]),
    );
    const person = candidates()[1];
    expect(person.querySelector(".mark")?.textContent).toBe("[キャラ]");
    expect(candidates()[0].querySelector(".mark")?.textContent).toBe("[SET]");
    await fireEvent.keyDown(prompt, { key: "ArrowDown" });
    await fireEvent.keyDown(prompt, { key: "ArrowDown" });
    await fireEvent.keyDown(prompt, { key: "Enter" });
    expect(prompt.value).toBe("1other, robot, blue_eyes, ");

    // a model prompted with words is given the description
    await fireEvent.change(screen.getByRole("combobox", { name: "モデル" }), {
      target: { value: "plain-krea" },
    });
    await type(prompt, "さんぷ");
    await waitFor(() => expect(candidates()).toHaveLength(1));
    await fireEvent.keyDown(prompt, { key: "Tab" });
    expect(prompt.value).toBe("A small blue robot with round eyes., ");
  });

  it("put their pictures into an edit from the first, up to what the model takes, telling how many do not go in", async () => {
    const desk = new FakeDesk();
    const [a, b, c] = [
      desk.shelved("gacha"),
      desk.shelved("gacha"),
      desk.shelved("gacha"),
    ];
    desk.character({ name: "Sample Fox" }, [c.id, b.id, a.id]);
    edit.draft.model = "two-edit";
    await opened(desk);
    go("edit");
    await screen.findByRole("form", { name: "加工" });
    await waitFor(() => expect(edit.limit).toBe(2));
    await fireEvent.click(
      screen.getByRole("button", { name: "キャラクターから入れる" }),
    );
    const chooser = await screen.findByRole("dialog", {
      name: "キャラクターから入れる",
    });
    const fox = await within(chooser).findByRole("button", {
      name: /Sample Fox/,
    });
    expect(fox.textContent).toContain("3枚中2枚が入ります");
    await fireEvent.click(fox);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(edit.draft.inputs).toEqual([c.id, b.id]);
    expect(
      screen.getByText(
        "「Sample Fox」の3枚中2枚を入れました。残りの1枚はこのモデルの2枚を超えます",
      ),
    ).toBeTruthy();
    expect(
      (
        screen.getByRole("button", {
          name: "キャラクターから入れる",
        }) as HTMLButtonElement
      ).disabled,
      "the model takes no more",
    ).toBe(true);
    await waitFor(() =>
      expect(document.activeElement, "the keys go on to the instruction").toBe(
        screen.getByLabelText("指示"),
      ),
    );

    // a model that takes all of them
    await fireEvent.change(screen.getByLabelText("加工のモデル"), {
      target: { value: "many-edit" },
    });
    await fireEvent.click(
      screen.getByRole("button", { name: "キャラクターから入れる" }),
    );
    const again = await screen.findByRole("dialog", {
      name: "キャラクターから入れる",
    });
    const all = await within(again).findByRole("button", {
      name: /Sample Fox/,
    });
    expect(all.textContent).toContain(
      "3枚中1枚が入ります（2枚は入力にあります）",
    );
    await fireEvent.click(all);
    expect(edit.draft.inputs).toEqual([c.id, b.id, a.id]);
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe(
        "キャラクターから入れる",
      ),
    );
    expect(edit.note).toBeNull();
  });

  it("keep a picture they hold on the shelf, telling who holds it when it is to be deleted", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    desk.character({ name: "Sample One" }, [a.id]);
    desk.character({ name: "Sample Two" }, [a.id]);
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    await fireEvent.click(shelfCell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    await fireEvent.click(within(viewer).getByRole("button", { name: "削除" }));
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "削除する" }),
    );
    expect((await within(viewer).findByRole("alert")).textContent?.trim()).toBe(
      `消せません: picture ${a.id} cannot be deleted while it is a picture of the characters Sample Two, Sample One (take it off them)`,
    );
    expect(desk.finals).toHaveLength(1);
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe("削除"),
    );
  });

  it("shows linked 3D models in CharacterEditor and preserves character filter when navigating to Models3dScreen", async () => {
    const desk = new FakeDesk();
    const alice = desk.character({ name: "Alice" });
    const bob = desk.character({ name: "Bob" });
    desk.models3d = [
      {
        id: 101,
        name: "Alice 3D",
        reading: "ありす",
        character_id: alice.id,
        source_picture: null,
        source_turnaround: 1,
        mesh_backend: "trellis2",
        rig_backend: "unirig",
        format: "fbx",
        rigged: true,
        has_raw: true,
        state: "ready",
        error: null,
        created: 100,
        updated: 200,
      },
      {
        id: 102,
        name: "Bob 3D",
        reading: "ぼぶ",
        character_id: bob.id,
        source_picture: null,
        source_turnaround: null,
        mesh_backend: "import",
        rig_backend: "none",
        format: "vrm",
        rigged: true,
        has_raw: false,
        state: "ready",
        error: null,
        created: 100,
        updated: 200,
      },
    ];
    await opened(desk);
    await toScreen("キャラクター");
    await screen.findByText("Alice");

    // 1. Clicking linked 3D model link on CharactersScreen preserves character_id filter on Models3dScreen
    const linkBtn = document.querySelector<HTMLButtonElement>(
      `[data-character="${alice.id}"] [data-character-models3d]`,
    )!;
    expect(linkBtn.textContent).toContain("3Dモデル 1件");
    await fireEvent.click(linkBtn);
    await waitFor(() => {
      expect(router.screen).toBe("models3d");
      expect(window.location.search).toBe(`?character_id=${alice.id}`);
      expect(screen.getByText("Alice 3D")).toBeTruthy();
      expect(screen.queryByText("Bob 3D")).toBeNull();
    });

    // 2. CharacterEditor shows linked 3D models and navigates to filtered Models3dScreen
    await toScreen("キャラクター");
    await fireEvent.click(
      await screen.findByRole("button", { name: "「Bob」を変える" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "キャラクターを変える",
    });
    await waitFor(() => {
      expect(within(dialog).getByText("Bob 3D")).toBeTruthy();
      expect(within(dialog).queryByText("Alice 3D")).toBeNull();
    });
    await fireEvent.click(
      dialog.querySelector<HTMLButtonElement>("[data-open-models3d]")!,
    );
    await waitFor(() => {
      expect(router.screen).toBe("models3d");
      expect(window.location.search).toBe(`?character_id=${bob.id}`);
      expect(screen.getByText("Bob 3D")).toBeTruthy();
      expect(screen.queryByText("Alice 3D")).toBeNull();
    });
  });
});
