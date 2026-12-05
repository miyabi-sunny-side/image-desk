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
import { bundling } from "./lib/bundling.svelte";
import { dictionary } from "./lib/dictionary.svelte";
import { form } from "./lib/draft.svelte";
import { edit } from "./lib/edit.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { imports } from "./lib/imports.svelte";
import { loras } from "./lib/loras.svelte";
import { panels } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";
import { rail, showTab, toScreen } from "./shell";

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

function cell(id: number): HTMLElement {
  return document.querySelector<HTMLElement>(
    `[data-region=finals] [data-cell][data-id="${id}"]`,
  )!;
}

/** A drag of files over the page, as `type` of it. */
async function drag(type: "dragEnter" | "dragLeave" | "drop") {
  await fireEvent[type](window, {
    dataTransfer: { types: ["Files"], files: [] },
  });
}

describe("the desks and their words", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    edit.draft = { model: null, inputs: [], prompt: "", count: 2, seed: null };
    imports.failures = [];
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    panels.tags = false;
    bundling.asked = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("go from desk to desk by g and e from any screen, by the menu too, each screen named in the title", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    expect(document.title).toBe("ガチャ - image-desk");
    cell(a.id).focus();
    await fireEvent.keyDown(cell(a.id), { key: "e" });
    expect(router.screen).toBe("edit");
    expect(document.title).toBe("加工 - image-desk");
    await fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "g",
    });
    expect(router.screen).toBe("gacha");
    // not from a field, whose keys are typed
    const prompt = screen.getByLabelText("プロンプト");
    prompt.focus();
    await fireEvent.keyDown(prompt, { key: "e" });
    expect(router.screen).toBe("gacha");

    go("sets");
    await screen.findByRole("heading", { name: "プロンプトセット" });
    expect(document.title).toBe("プロンプトセット - image-desk");
    await fireEvent.keyDown(document.body, { key: "e" });
    expect(router.screen).toBe("edit");

    expect(
      within(rail())
        .getByRole("link", { name: "加工" })
        .getAttribute("aria-current"),
    ).toBe("page");
    await toScreen("ガチャ");
    expect(router.screen).toBe("gacha");
  });

  it("gather what is done with a picture elsewhere under one button of its viewer, opened and chosen by the keys", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    await fireEvent.click(cell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    const hand = within(viewer).getByRole("button", { name: "使う" });
    expect(hand.getAttribute("aria-expanded")).toBe("false");
    expect(
      within(viewer).queryByRole("button", { name: "加工へ渡す" }),
    ).toBeNull();
    hand.focus();
    await fireEvent.keyDown(hand, { key: "ArrowDown" });
    expect(hand.getAttribute("aria-expanded")).toBe("true");
    const choices = () =>
      [...viewer.querySelectorAll("#use-choices button")].map((one) =>
        one.textContent?.trim(),
      );
    expect(choices()).toEqual([
      "加工へ渡す",
      "一部を描き直す",
      "差分を作る (img2img)",
      "2倍化",
      "背景を切り抜く",
      "3D ポーズを抽出 (SAM 3D Body) 必要なモデル・ノードを導入してください",
      "360 度ターンアラウンドを作成 必要なモデル・ノードを導入してください",
      "型・流れを当てる…",
      "ラベル…",
      "キャラクターへ足す",
    ]);
    const on = () => document.activeElement?.textContent?.trim();
    await waitFor(() => expect(on()).toBe("加工へ渡す"));
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(on()).toBe("一部を描き直す");
    await fireEvent.keyDown(document.activeElement!, { key: "j" });
    expect(on()).toBe("差分を作る (img2img)");
    await fireEvent.keyDown(document.activeElement!, { key: "End" });
    expect(on()).toBe("キャラクターへ足す");
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(on(), "no going round").toBe("キャラクターへ足す");
    await fireEvent.keyDown(document.activeElement!, { key: "Home" });
    expect(on()).toBe("加工へ渡す");
    // Esc closes the choices alone, the viewer staying
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(hand.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(hand);
    expect(screen.getByRole("dialog", { name: /^本番/ })).toBe(viewer);
    // ↑ opens on the last; a choice pressed does its work
    await fireEvent.keyDown(hand, { key: "ArrowUp" });
    await waitFor(() => expect(on()).toBe("キャラクターへ足す"));
    await fireEvent.click(document.activeElement!);
    expect(
      await screen.findByRole("dialog", { name: "キャラクターへ足す" }),
    ).toBeTruthy();
  });

  it("show where files dragged over the page go, until they are dropped or leave", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    expect(screen.queryByText(/ここに落とすと棚に取り込みます/)).toBeNull();
    await drag("dragEnter");
    expect(screen.getByText(/ここに落とすと棚に取り込みます/)).toBeTruthy();
    await drag("dragLeave");
    expect(screen.queryByText(/ここに落とすと棚に取り込みます/)).toBeNull();
    await drag("dragEnter");
    await drag("drop");
    expect(screen.queryByText(/ここに落とすと棚に取り込みます/)).toBeNull();
  });

  it("tell a refusal of a picture brought in Japanese", async () => {
    const desk = new FakeDesk();
    desk.importRefusal = "the PNG is broken: it tells no size";
    await opened(desk);
    await imports.bring([
      new File([new Uint8Array([1, 2, 3])], "broken.png", {
        type: "image/png",
      }),
    ]);
    expect(
      await screen.findByText(
        "取り込めませんでした: broken.png: PNGが壊れています",
      ),
    ).toBeTruthy();
  });

  it("name the picture of a viewer by its kind, the target of the words on the edits as the instruction, and the keys of the desk shown", async () => {
    const desk = new FakeDesk();
    desk.installed(true);
    const brought = desk.shelved("import");
    desk.shelved("gacha");
    await opened(desk);
    await fireEvent.click(cell(brought.id));
    const viewer = await screen.findByRole("dialog", { name: /^取り込み/ });
    expect(within(viewer).getByRole("button", { name: "前の絵" })).toBeTruthy();
    expect(within(viewer).queryByText(/本番/)).toBeNull();
    await fireEvent.click(within(viewer).getByRole("button", { name: "削除" }));
    expect(
      within(viewer).getByText("この絵の PNG を削除します。"),
    ).toBeTruthy();
    await fireEvent.keyDown(viewer, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    go("edit");
    await screen.findByRole("form", { name: "加工" });
    await fireEvent.click(
      screen.getAllByRole("button", { name: "分類から語を選ぶ" })[0],
    );
    const panel = await screen.findByRole("dialog", {
      name: "分類から語を選ぶ",
    });
    expect(panel.textContent).toContain("指示へ");
    panels.tags = false;

    cell(brought.id).focus();
    await fireEvent.keyDown(cell(brought.id), { key: "?" });
    const keys = await screen.findByRole("dialog", { name: "キー操作" });
    expect(keys.textContent).toContain("指示へ");
    expect(keys.textContent).toContain("加工する（一覧が出ていても）");
    expect(keys.textContent).not.toContain("回す");
  });
});
