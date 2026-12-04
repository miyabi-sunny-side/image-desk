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
import { edit } from "./lib/edit.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { loras } from "./lib/loras.svelte";
import { go, router } from "./lib/router.svelte";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  album.labels = [];
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
}

function item(id: number): HTMLElement {
  return document.querySelector<HTMLElement>(`[data-item="${id}"]`)!;
}

describe("the inbox", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    edit.draft = { model: null, inputs: [], prompt: "", count: 2, seed: null };
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("tells how many pictures wait from any screen, and each with who sent it, what they ask and where it came from", async () => {
    const desk = new FakeDesk();
    desk.handIn("video-tool", {
      note: "make the sky a sunset",
      source: "clip 3, frame 120",
      name: "frame-120.png",
    });
    desk.handIn("sketch-app");
    await opened(desk);
    expect(screen.getByRole("banner").textContent).toContain("受信箱 2");
    go("settings");
    await screen.findByRole("heading", { name: "設定" });
    expect(screen.getByRole("banner").textContent).toContain("受信箱 2");
    // the header leads to it
    await fireEvent.click(
      within(screen.getByRole("banner")).getByRole("button", {
        name: "受信箱 2",
      }),
    );
    await screen.findByRole("heading", { name: "受信箱" });
    expect(window.location.pathname).toBe("/inbox");
    go("settings");
    await screen.findByRole("heading", { name: "設定" });
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
    await fireEvent.click(
      within(document.querySelector<HTMLElement>("nav.menu")!).getByRole(
        "button",
        { name: "受信箱（2）" },
      ),
    );
    await screen.findByRole("heading", { name: "受信箱" });
    expect(window.location.pathname).toBe("/inbox");
    await waitFor(() => expect(item(1)).toBeTruthy());
    expect(item(1).textContent?.replace(/\s+/g, " ")).toContain(
      "video-tool make the sky a sunset 出どころ: clip 3, frame 120 frame-120.png 640×480",
    );
    expect(item(2).textContent).toContain("sketch-app");
  });

  it("takes a picture onto the shelf and into the album with labels, a label named anew made", async () => {
    const desk = new FakeDesk();
    const sky = desk.labeled("Sky");
    const handed = desk.handIn("video-tool");
    desk.handIn("sketch-app");
    await opened(desk);
    go("inbox");
    await waitFor(() => expect(item(handed.id)).toBeTruthy());
    await fireEvent.click(
      within(item(handed.id)).getByRole("button", { name: "受け取る…" }),
    );
    const into = within(item(handed.id));
    expect(
      (into.getByLabelText("アルバムに入れる") as HTMLInputElement).checked,
    ).toBe(true);
    // the labels there are offered as one is typed, the first chosen; a name no label has is
    // made
    const field = into.getByLabelText("ラベル（任意）");
    await fireEvent.input(field, { target: { value: "sk" } });
    await fireEvent.keyDown(field, { key: "Enter" });
    await fireEvent.input(field, { target: { value: "Sunset" } });
    await fireEvent.keyDown(field, { key: "Enter" });
    expect(
      [
        ...into
          .getByRole("list", { name: "貼るラベル" })
          .querySelectorAll("li"),
      ].map((one) => one.textContent?.trim()),
    ).toEqual(["Sky", "Sunset"]);
    await fireEvent.click(into.getByRole("button", { name: "受け取る" }));
    expect(
      await screen.findByText(/受け取りました。棚に並びます/),
    ).toBeTruthy();
    const sunset = desk.labels.find((one) => one.name === "Sunset")!;
    expect(desk.sent.find((one) => one.path.endsWith("/take"))?.body).toEqual({
      album: true,
      labels: [sky.id, sunset.id],
    });
    expect(desk.inbox.map((one) => one.sender)).toEqual(["sketch-app"]);
    const brought = desk.finals[0];
    expect(desk.album[0]).toMatchObject({
      id: brought.id,
      labels: [sky.id, sunset.id],
    });
    await waitFor(() =>
      expect(screen.getByRole("banner").textContent).toContain("受信箱 1"),
    );
  });

  it("takes a picture as the next picture of the edit, which is shown", async () => {
    const desk = new FakeDesk();
    const handed = desk.handIn("video-tool");
    await opened(desk);
    go("inbox");
    await waitFor(() => expect(item(handed.id)).toBeTruthy());
    await fireEvent.click(
      within(item(handed.id)).getByRole("button", { name: "受け取る…" }),
    );
    const into = within(item(handed.id));
    await fireEvent.click(into.getByLabelText("アルバムに入れる"));
    await fireEvent.click(into.getByLabelText("加工の入力にする"));
    await fireEvent.click(into.getByRole("button", { name: "受け取る" }));
    await waitFor(() => expect(router.screen).toBe("edit"));
    expect(edit.draft.inputs).toEqual([desk.finals[0].id]);
    // the keys on the instruction of the edit
    await waitFor(() => expect(document.activeElement?.id).toBe("positive"));
    expect(desk.sent.find((one) => one.path.endsWith("/take"))?.body).toEqual({
      album: false,
    });
  });

  it("calls the taking off by Esc, the keys back on where it began", async () => {
    const desk = new FakeDesk();
    const handed = desk.handIn("video-tool");
    await opened(desk);
    go("inbox");
    await waitFor(() => expect(item(handed.id)).toBeTruthy());
    await fireEvent.click(
      within(item(handed.id)).getByRole("button", { name: "受け取る…" }),
    );
    const field = within(item(handed.id)).getByLabelText("ラベル（任意）");
    await fireEvent.input(field, { target: { value: "Sky" } });
    // what is typed goes first, then the taking
    await fireEvent.keyDown(field, { key: "Escape" });
    expect((field as HTMLInputElement).value).toBe("");
    await fireEvent.keyDown(field, { key: "Escape" });
    await waitFor(() =>
      expect(
        within(item(handed.id)).queryByRole("button", { name: "受け取る" }),
      ).toBeNull(),
    );
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(item(handed.id)).getByRole("button", { name: "受け取る…" }),
      ),
    );
  });

  it("throws a picture away once asked again", async () => {
    const desk = new FakeDesk();
    const handed = desk.handIn("video-tool");
    await opened(desk);
    go("inbox");
    await waitFor(() => expect(item(handed.id)).toBeTruthy());
    await fireEvent.click(
      within(item(handed.id)).getByRole("button", { name: "捨てる" }),
    );
    const confirm = await screen.findByRole("dialog", {
      name: "預かった絵を捨てる",
    });
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "捨てる" }),
    );
    expect(await screen.findByText("捨てました")).toBeTruthy();
    expect(desk.inbox).toEqual([]);
    expect(desk.finals).toEqual([]);
    expect(await screen.findByText(/預かった絵はありません/)).toBeTruthy();
  });
});
