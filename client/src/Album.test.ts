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
import { album } from "./lib/album.svelte";
import { dictionary } from "./lib/dictionary.svelte";
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { labeling } from "./lib/labeling.svelte";
import { loras } from "./lib/loras.svelte";
import { go } from "./lib/router.svelte";
import { selection } from "./lib/selection.svelte";
import { thumbs } from "./lib/thumbs.svelte";
import { handOn } from "./viewing";
import { toScreen } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  album.labels = [];
  album.failed = null;
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
  await waitFor(() => expect(album.count).toBe(desk.album.length));
}

function shelfCell(id: number): HTMLElement {
  return document.querySelector<HTMLElement>(
    `.shelf-screen [data-cell][data-id="${id}"]`,
  )!;
}

function albumCell(id: number): HTMLElement | null {
  return document.querySelector<HTMLElement>(
    `.album-screen [data-cell][data-id="${id}"]`,
  );
}

async function toShelf() {
  go("shelf");
  await screen.findByRole("heading", { name: "棚" });
}

/** Types `text` into the field of the labels and puts the label chosen by `downs` presses of
 * ↓ (none: what is typed). */
async function putLabel(text: string, downs = 0) {
  const field = screen.getByLabelText("貼るラベル");
  await fireEvent.input(field, { target: { value: text } });
  for (let at = 0; at < downs; at += 1) {
    await fireEvent.keyDown(field, { key: "ArrowDown" });
  }
  await fireEvent.keyDown(field, { key: "Enter" });
}

describe("the album", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    selection.stop();
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    labeling.asked = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("hold what narrows, sizes and chooses their pictures in the one row at the head of the shelf and of the album, the size chosen for both", async () => {
    await opened(new FakeDesk());
    const frame = document.querySelector<HTMLElement>("[data-thumbs]")!;
    /** What the row at the head of the screen shown holds, by its names, in order. */
    const held = () =>
      [
        ...document.querySelectorAll(
          ".screen-bar :is(h1, select, [role=radiogroup], button:not([role=radio]))",
        ),
      ].map((one) => one.getAttribute("aria-label") ?? one.textContent?.trim());
    const size = (name: string) =>
      within(screen.getByRole("radiogroup", { name: "絵の大きさ" })).getByRole(
        "radio",
        { name },
      );

    await toShelf();
    expect(held()).toEqual([
      "棚",
      "棚の絵の種類",
      "絵の大きさ",
      "取り込む",
      "選ぶ",
    ]);
    expect(size("M").getAttribute("aria-checked")).toBe("true");
    await fireEvent.click(size("L"));
    expect(frame.dataset.thumbs).toBe("l");

    go("album");
    await screen.findByRole("heading", { name: "アルバム" });
    expect(held()).toEqual([
      "アルバム",
      "アルバムの絵の種類",
      "絵の大きさ",
      "選ぶ",
      "ラベルを整える",
    ]);
    expect(size("L").getAttribute("aria-checked")).toBe("true");
    await fireEvent.click(size("S"));
    expect(frame.dataset.thumbs).toBe("s");
    thumbs.choose("m");
  });

  it("takes a picture in and out by s on its cell and in its viewer, marked where it is in", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    await toShelf();
    shelfCell(a.id).focus();
    await fireEvent.keyDown(shelfCell(a.id), { key: "s" });
    await waitFor(() =>
      expect(desk.album.map((one) => one.id)).toEqual([a.id]),
    );
    await waitFor(() =>
      expect(shelfCell(a.id).getAttribute("aria-label")).toContain(
        "（アルバム）",
      ),
    );
    expect(shelfCell(a.id).querySelector(".kept")).toBeTruthy();

    await fireEvent.click(shelfCell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    const star = within(viewer).getByRole("button", {
      name: "アルバムから外す",
    });
    expect(star.getAttribute("aria-pressed")).toBe("true");
    await fireEvent.keyDown(star, { key: "s" });
    await waitFor(() => expect(desk.album).toEqual([]));
    expect(
      await within(viewer).findByRole("button", { name: "アルバムに入れる" }),
    ).toBeTruthy();
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "アルバムに入れる" }),
    );
    await waitFor(() => expect(desk.album).toHaveLength(1));
  });

  it("asks before a picture is taken out with its labels, telling them; one without goes at once", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    desk.labeled("Sky", [a.id]);
    desk.labeled("Sea", [a.id]);
    desk.album.push({ id: b.id, added: 1, labels: [] });
    await opened(desk);
    await toShelf();
    shelfCell(a.id).focus();
    await fireEvent.keyDown(shelfCell(a.id), { key: "s" });
    const asked = await screen.findByRole("dialog", {
      name: "アルバムから外す",
    });
    expect(asked.textContent).toContain("ラベル「Sea」「Sky」もはがれます");
    // called off: it stays, the keys back on its cell
    await fireEvent.click(
      within(asked).getByRole("button", { name: "キャンセル" }),
    );
    await waitFor(() => expect(document.activeElement).toBe(shelfCell(a.id)));
    expect(desk.album.map((one) => one.id).sort()).toEqual([a.id, b.id].sort());
    // asked again, and taken out with them
    await fireEvent.keyDown(shelfCell(a.id), { key: "s" });
    await fireEvent.click(
      within(
        await screen.findByRole("dialog", { name: "アルバムから外す" }),
      ).getByRole("button", { name: "外す" }),
    );
    await waitFor(() =>
      expect(desk.album.map((one) => one.id)).toEqual([b.id]),
    );
    await waitFor(() => expect(document.activeElement).toBe(shelfCell(a.id)));
    // one without a label goes at once
    shelfCell(b.id).focus();
    await fireEvent.keyDown(shelfCell(b.id), { key: "s" });
    await waitFor(() => expect(desk.album).toEqual([]));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("goes through the album's pictures as narrowed in a viewer opened there, the keys back on the last", async () => {
    const desk = new FakeDesk();
    const [a, b, c] = [
      desk.shelved("gacha"),
      desk.shelved("gacha"),
      desk.shelved("gacha"),
    ];
    desk.labeled("Sky", [a.id, c.id]);
    desk.labeled("Sea", [b.id]);
    await opened(desk);
    go("album");
    await waitFor(() => expect(albumCell(b.id)).toBeTruthy());
    const narrow = screen.getByRole("group", { name: "ラベルで絞る" });
    await fireEvent.click(within(narrow).getByRole("button", { name: /^Sky/ }));
    await waitFor(() => expect(albumCell(b.id)).toBeNull());
    const order = [
      ...document.querySelectorAll<HTMLElement>(".album-screen [data-cell]"),
    ].map((cell) => Number(cell.dataset.id));
    expect(order.sort()).toEqual([a.id, c.id].sort());
    const shown = [
      ...document.querySelectorAll<HTMLElement>(".album-screen [data-cell]"),
    ].map((cell) => Number(cell.dataset.id));

    await fireEvent.click(albumCell(shown[0])!);
    await screen.findByRole("dialog", { name: "本番 1/2" });
    await fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "l",
    });
    await screen.findByRole("dialog", { name: "本番 2/2" });
    // the last of them: on to none outside it
    await fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "l",
    });
    expect(screen.getByRole("dialog", { name: "本番 2/2" })).toBeTruthy();
    await fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "Escape",
    });
    await waitFor(() =>
      expect(document.activeElement).toBe(albumCell(shown[1])),
    );
  });

  it("keeps the keys among its pictures when the one they are on is taken out by s", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    desk.album.push({ id: a.id, added: 2, labels: [] });
    desk.album.push({ id: b.id, added: 1, labels: [] });
    await opened(desk);
    go("album");
    await waitFor(() => expect(albumCell(b.id)).toBeTruthy());
    const [first, second] = [
      ...document.querySelectorAll<HTMLElement>(".album-screen [data-cell]"),
    ];
    first.focus();
    await fireEvent.keyDown(first, { key: "s" });
    await waitFor(() => expect(first.isConnected).toBe(false));
    await waitFor(() =>
      expect(document.activeElement).toBe(albumCell(Number(second.dataset.id))),
    );
  });

  it("offers the labels with one chosen: the very name, else the first; one is made only from 新しく作る", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    desk.labeled("kensa");
    desk.labeled("Sky");
    await opened(desk);
    await toShelf();
    shelfCell(a.id).focus();
    await fireEvent.keyDown(shelfCell(a.id), { key: "L", shiftKey: true });
    const dialog = await screen.findByRole("dialog", { name: "ラベル" });
    const field = within(dialog).getByLabelText("貼るラベル");
    await fireEvent.input(field, { target: { value: "sky" } });
    expect(
      within(dialog)
        .getByRole("option", { selected: true })
        .textContent?.trim(),
      "the very name",
    ).toBe("Sky");
    await fireEvent.input(field, { target: { value: "ken" } });
    expect(
      within(dialog)
        .getByRole("option", { selected: true })
        .textContent?.trim(),
      "else the first",
    ).toBe("kensa");
    await fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() =>
      expect(desk.album).toEqual([
        expect.objectContaining({ id: a.id, labels: [1] }),
      ]),
    );
    expect(desk.labels.map((one) => one.name)).toEqual(["kensa", "Sky"]);
    // made anew only from its own line
    await fireEvent.input(field, { target: { value: "ken" } });
    await fireEvent.keyDown(field, { key: "ArrowDown" });
    expect(
      within(dialog)
        .getByRole("option", { selected: true })
        .textContent?.replace(/\s+/g, " ")
        .trim(),
    ).toBe("新しく作る ken");
    await fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() =>
      expect(desk.labels.map((one) => one.name)).toEqual([
        "kensa",
        "Sky",
        "ken",
      ]),
    );
    expect(
      within(dialog).getAllByRole("button", { name: "閉じる" }),
      "one way to close it",
    ).toHaveLength(1);
  });

  it("keeps the place of the labels in the viewer of a picture without any, to put one on", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    await toShelf();
    await fireEvent.click(shelfCell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    const labels = within(viewer).getByRole("list", { name: "この絵のラベル" });
    expect(
      within(labels)
        .getByRole("button", { name: "ラベルを貼る" })
        .textContent?.trim(),
      "named in words, not by its sign alone",
    ).toBe("ラベル");
  });

  it("marks the pictures of the shelf as they tell themselves, without reading the album at the start", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    desk.labeled("Sky", [a.id]);
    const asked: string[] = [];
    const answer = desk.fetch;
    vi.stubGlobal("fetch", (url: string, init?: RequestInit) => {
      asked.push(String(url));
      return answer(url, init);
    });
    render(App);
    await waitFor(() => expect(feed.state).toBe("ready"));
    await toShelf();
    expect(shelfCell(a.id).getAttribute("aria-label")).toContain(
      "（アルバム）",
    );
    expect(shelfCell(b.id).getAttribute("aria-label")).not.toContain(
      "（アルバム）",
    );
    expect(asked.some((one) => one.startsWith("/api/album"))).toBe(false);
  });

  it("shows the labels of a picture in its viewer, each taken off there, more put on from there", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    desk.labeled("Sky", [a.id]);
    desk.labeled("Sea", [a.id]);
    await opened(desk);
    await toShelf();
    await fireEvent.click(shelfCell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    const labels = within(viewer).getByRole("list", { name: "この絵のラベル" });
    expect(labels.textContent?.replace(/\s+/g, " ").trim()).toBe(
      "Sea Sky ラベル",
    );
    await fireEvent.click(
      within(labels).getByRole("button", { name: "「Sea」をはがす" }),
    );
    await waitFor(() =>
      expect(
        within(viewer)
          .getByRole("list", { name: "この絵のラベル" })
          .textContent?.replace(/\s+/g, " ")
          .trim(),
      ).toBe("Sky ラベル"),
    );
    expect(desk.album[0].labels).toEqual([1]);
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "ラベルを貼る" }),
    );
    const dialog = await screen.findByRole("dialog", { name: "ラベル" });
    expect(within(dialog).getByText(/1枚に貼ります/)).toBeTruthy();
    await putLabel("Robot");
    await waitFor(() =>
      expect(
        within(viewer)
          .getByRole("list", { name: "この絵のラベル" })
          .textContent?.replace(/\s+/g, " ")
          .trim(),
      ).toBe("Robot Sky ラベル"),
    );
  });

  it("puts labels on the pictures chosen on the shelf at once, the labels there are offered as one is typed", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    const sky = desk.labeled("Sky");
    desk.labeled("Sea");
    await opened(desk);
    await toShelf();
    await fireEvent.click(screen.getByRole("button", { name: "選ぶ" }));
    await fireEvent.click(shelfCell(a.id));
    await fireEvent.click(shelfCell(b.id));
    await fireEvent.click(
      within(screen.getByRole("group", { name: "選んだ絵" })).getByRole(
        "button",
        { name: "ラベル…" },
      ),
    );
    const dialog = await screen.findByRole("dialog", { name: "ラベル" });
    expect(within(dialog).getByText(/2枚に貼ります/)).toBeTruthy();
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByLabelText("貼るラベル")),
    );
    await fireEvent.input(screen.getByLabelText("貼るラベル"), {
      target: { value: "s" },
    });
    expect(
      within(dialog)
        .getAllByRole("option")
        .map((one) => one.textContent?.replace(/\s+/g, " ").trim()),
    ).toEqual(["Sky", "Sea", "新しく作る s"]);
    // the label offered first is the one chosen: Enter takes it
    await putLabel("sk");
    await waitFor(() =>
      expect(
        desk.sent.filter((one) => one.method === "PUT").map((one) => one.path),
      ).toEqual([
        `/api/album/${a.id}/labels/${sky.id}`,
        `/api/album/${b.id}/labels/${sky.id}`,
      ]),
    );
    // a name no label has makes one; the field is let go of once the label is put
    await waitFor(() =>
      expect(
        (screen.getByLabelText("貼るラベル") as HTMLInputElement).value,
      ).toBe(""),
    );
    await putLabel("Night sky");
    await waitFor(() =>
      expect(desk.labels.map((one) => one.name)).toContain("Night sky"),
    );
    const borne = await within(dialog).findByRole("list", {
      name: "貼ってあるラベル",
    });
    await waitFor(() =>
      expect(borne.textContent?.replace(/\s+/g, " ")).toContain(
        "Night sky 2/2 Sky 2/2",
      ),
    );
    expect(desk.album.map((one) => one.id).sort()).toEqual([a.id, b.id].sort());
    // taken off all of them
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "「Sky」をはがす" }),
    );
    await waitFor(() =>
      expect(desk.album.every((one) => !one.labels.includes(sky.id))).toBe(
        true,
      ),
    );
  });

  it("opens the labels of the picture the keys are on by Shift+L", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    await toShelf();
    shelfCell(a.id).focus();
    await fireEvent.keyDown(shelfCell(a.id), { key: "L", shiftKey: true });
    const dialog = await screen.findByRole("dialog", { name: "ラベル" });
    expect(within(dialog).getByText(/1枚に貼ります/)).toBeTruthy();
    await putLabel("Robot");
    await waitFor(() =>
      expect(desk.album).toEqual([
        expect.objectContaining({ id: a.id, labels: [1] }),
      ]),
    );
    await fireEvent.click(
      within(dialog).getAllByRole("button", { name: "閉じる" }).at(-1)!,
    );
    await waitFor(() => expect(document.activeElement).toBe(shelfCell(a.id)));
  });

  it("lists its pictures on a screen of its own, narrowed by every label chosen, chosen ones labeled or taken out", async () => {
    const desk = new FakeDesk();
    const [a, b, c] = [
      desk.shelved("gacha"),
      desk.shelved("gacha"),
      desk.shelved("gacha"),
    ];
    const sky = desk.labeled("Sky", [a.id, b.id]);
    desk.labeled("Sea", [b.id]);
    await opened(desk);
    await toScreen("アルバム");
    await screen.findByRole("heading", { name: "アルバム" });
    expect(window.location.pathname).toBe("/album");
    await waitFor(() => expect(albumCell(a.id)).toBeTruthy());
    expect(albumCell(c.id), "not in the album").toBeNull();
    expect(albumCell(b.id)?.getAttribute("aria-label")).toContain("Sea・Sky");

    const narrow = screen.getByRole("group", { name: "ラベルで絞る" });
    await fireEvent.click(within(narrow).getByRole("button", { name: /^Sea/ }));
    await waitFor(() => expect(albumCell(a.id)).toBeNull());
    expect(albumCell(b.id)).toBeTruthy();
    await fireEvent.click(within(narrow).getByRole("button", { name: /^Sea/ }));
    await waitFor(() => expect(albumCell(a.id)).toBeTruthy());

    // chosen by x, and taken out
    albumCell(a.id)!.focus();
    await fireEvent.keyDown(albumCell(a.id)!, { key: "x" });
    expect(selection.ids).toEqual([a.id]);
    await fireEvent.click(
      within(screen.getByRole("group", { name: "選んだ絵" })).getByRole(
        "button",
        { name: "アルバムから外す" },
      ),
    );
    // its label goes with it: told first, and asked again
    const asked = await screen.findByRole("dialog", {
      name: "アルバムから外す",
    });
    expect(asked.textContent).toContain("ラベル「Sky」もはがれます");
    await fireEvent.click(within(asked).getByRole("button", { name: "外す" }));
    await waitFor(() => expect(albumCell(a.id)).toBeNull());
    expect(
      desk.finals.some((one) => one.id === a.id),
      "it stays on the shelf",
    ).toBe(true);
    expect(sky.id).toBe(1);
  });

  it("renames its labels, refusing a name another has, and lets one go, its pictures staying", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    desk.labeled("Sky", [a.id]);
    desk.labeled("Sea");
    await opened(desk);
    go("album");
    await fireEvent.click(
      await screen.findByRole("button", { name: "ラベルを整える" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "ラベルを整える",
    });
    await fireEvent.click(
      within(dialog).getByRole("button", {
        name: "ラベル「Sky」の名前を変える",
      }),
    );
    await fireEvent.input(within(dialog).getByLabelText("新しい名前"), {
      target: { value: "sea" },
    });
    await fireEvent.click(within(dialog).getByRole("button", { name: "保存" }));
    expect(
      await within(dialog).findByText(
        "同じ名前のラベルがあります。別の名前にしてください",
      ),
    ).toBeTruthy();
    await fireEvent.input(within(dialog).getByLabelText("新しい名前"), {
      target: { value: "Blue sky" },
    });
    await fireEvent.click(within(dialog).getByRole("button", { name: "保存" }));
    await waitFor(() =>
      expect(desk.labels.map((one) => one.name)).toEqual(["Blue sky", "Sea"]),
    );
    await fireEvent.click(
      await within(dialog).findByRole("button", {
        name: "ラベル「Blue sky」を消す",
      }),
    );
    const confirm = await screen.findByRole("dialog", { name: "ラベルを消す" });
    expect(confirm.textContent).toContain("絵はアルバムに残ります");
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "消す" }),
    );
    await waitFor(() =>
      expect(desk.labels.map((one) => one.name)).toEqual(["Sea"]),
    );
    expect(desk.album.map((one) => one.id)).toEqual([a.id]);
  });

  it("tells, as the desk does, why a picture of it cannot be deleted", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    desk.labeled("Sky", [a.id]);
    await opened(desk);
    await toShelf();
    await fireEvent.click(shelfCell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    await fireEvent.click(within(viewer).getByRole("button", { name: "削除" }));
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "削除する" }),
    );
    expect((await within(viewer).findByRole("alert")).textContent?.trim()).toBe(
      `消せません: picture ${a.id} cannot be deleted while it is in the album (take it out of the album)`,
    );
  });

  it("offers its pictures, narrowed by labels, to choose those of a character from", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    desk.labeled("Robot", [a.id]);
    desk.labeled("Sky", [b.id]);
    await opened(desk);
    go("characters");
    await fireEvent.click(
      await screen.findByRole("button", { name: "新しいキャラクター" }),
    );
    const editor = await screen.findByRole("dialog", {
      name: "新しいキャラクター",
    });
    await fireEvent.click(
      within(editor).getByRole("button", { name: "棚から選ぶ" }),
    );
    const picker = await screen.findByRole("dialog", { name: "棚から選ぶ" });
    await fireEvent.click(
      within(picker).getByRole("button", { name: /^アルバム/ }),
    );
    await fireEvent.click(
      await within(picker).findByRole("button", { name: /^Robot/ }),
    );
    await waitFor(() =>
      expect(
        within(picker)
          .getAllByRole("button", { name: /^本番 \d+/ })
          .map((one) => one.getAttribute("aria-label")),
      ).toEqual([`本番 ${a.id}`]),
    );
    await fireEvent.click(
      within(picker).getByRole("button", { name: `本番 ${a.id}` }),
    );
    await fireEvent.click(
      within(picker).getAllByRole("button", { name: "閉じる" }).at(-1)!,
    );
    expect(
      [...editor.querySelectorAll<HTMLElement>("[data-picture]")].map(
        (row) => row.dataset.picture,
      ),
    ).toEqual([String(a.id)]);
  });
});
