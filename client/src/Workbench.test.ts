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
import { edit } from "./lib/edit.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { loras } from "./lib/loras.svelte";
import { panels } from "./lib/panels.svelte";
import PosesScreen from "./lib/PosesScreen.svelte";
import { go, router } from "./lib/router.svelte";
import { working } from "./lib/working.svelte";
import { showTab, toScreen } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
  await showTab("最近の棚");
}

async function toEdits() {
  await toScreen("加工");
  await waitFor(() => expect(router.screen).toBe("edit"));
  return screen.findByRole("form", { name: "加工" });
}

describe("unified 6-mode edit workbench and exposed generation settings", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
    edit.reset?.();
    edit.draft = { model: null, inputs: [], prompt: "", count: 2, seed: null };
    working.told = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    panels.tags = false;
    panels.history = false;
    edit.reset?.();
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("exposes all 6 processing modes on /edit with at most one primary button per mode", async () => {
    const desk = new FakeDesk();
    desk.shelved("gacha");
    await opened(desk);
    const editForm = await toEdits();

    const modeGroup = within(editForm).getByRole("group", {
      name: "加工の種類",
    });
    const labels = [...modeGroup.querySelectorAll("button")].map((b) =>
      b.textContent?.trim(),
    );
    expect(labels).toEqual([
      "指示編集",
      "背景透過",
      "高解像度",
      "360°回転",
      "差分作成",
      "部分修正",
    ]);

    for (const label of labels) {
      await fireEvent.click(
        within(modeGroup).getByRole("button", { name: label! }),
      );
      expect(
        document.querySelectorAll(".btn.primary").length,
        `single primary button in ${label}`,
      ).toBeLessThanOrEqual(1);
    }
  });

  it("runs cutout with selectable background color and stays visible with reason when uncataloged", async () => {
    const desk = new FakeDesk();
    const pic = desk.shelved("gacha");
    await opened(desk);
    const editForm = await toEdits();

    await fireEvent.click(
      within(editForm).getByRole("button", { name: "背景透過" }),
    );
    const cell = document.querySelector<HTMLElement>(
      `[data-region=finals] [data-cell][data-id="${pic.id}"]`,
    )!;
    cell.focus();
    await fireEvent.keyDown(cell, { key: "a" });

    await fireEvent.click(within(editForm).getByRole("button", { name: "白" }));
    await fireEvent.click(
      within(editForm).getByRole("button", { name: /^背景を切り抜く/ }),
    );

    await waitFor(() =>
      expect(
        desk.sent.find((one) => one.path === "/api/cutouts")?.body,
      ).toEqual({
        picture: pic.id,
        tool: "sample-cut",
        background: "white",
      }),
    );

    // When catalog has no tools at all, cutout mode still renders and explains why
    cleanup();
    feed.stop();
    const emptyDesk = new FakeDesk();
    emptyDesk.tools = [];
    await opened(emptyDesk);
    const emptyForm = await toEdits();
    await fireEvent.click(
      within(emptyForm).getByRole("button", { name: "背景透過" }),
    );
    expect(emptyForm.textContent).toContain("道具がありません");
    expect(
      (
        within(emptyForm).getByRole("button", {
          name: /^背景を切り抜く/,
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);
  });

  it("runs 4x upscale with custom creativity and marks the result as 4倍 on the shelf", async () => {
    const desk = new FakeDesk();
    const pic = desk.shelved("gacha", { width: 512, height: 512 });
    await opened(desk);
    const editForm = await toEdits();

    await fireEvent.click(
      within(editForm).getByRole("button", { name: "高解像度" }),
    );
    edit.relay(pic.id);
    await waitFor(() =>
      expect(editForm.querySelector(`[data-input="${pic.id}"]`)).toBeTruthy(),
    );

    await fireEvent.click(
      within(editForm).getByRole("button", { name: "4倍" }),
    );
    await fireEvent.click(
      within(editForm).getByRole("button", { name: "高精細" }),
    );
    await fireEvent.click(
      within(editForm).getByRole("button", { name: /^高解像度化する/ }),
    );

    await waitFor(() =>
      expect(
        desk.sent.find((one) => one.path === "/api/upscales")?.body,
      ).toEqual({
        picture: pic.id,
        tool: "sample-sr",
        scale: 4,
        creativity: 7,
      }),
    );
    await waitFor(() =>
      expect(
        document.querySelector(
          `[data-region=finals] [data-cell][data-id="${desk.finals[0].id}"]`,
        )?.textContent,
      ).toContain("4倍"),
    );
  });

  it("creates a 360° turnaround with seed on /edit and saves any angle frame directly onto the shelf", async () => {
    const desk = new FakeDesk();
    desk.tools.push({
      id: "ta",
      kind: "minimini-h3-turnaround",
      does: "turnaround",
      name: "MiniMini-H3 360",
      available: true,
      missing: [],
      nodes: true,
    });
    const pic = desk.shelved("gacha");
    desk.turnarounds = [
      {
        id: 50,
        source_picture: pic.id,
        state: "done",
        video_file: "turnaround.mp4",
        frames: ["frames/000.png", "frames/001.png", "frames/002.png"],
        frame_count: 3,
        cutout: true,
        run_vggt: false,
        seed: 123,
        vggt_state: "idle",
        vggt_cameras_file: null,
        vggt_pointcloud_file: null,
        error: null,
        created: 100,
        updated: 200,
      },
    ];
    await opened(desk);
    const editForm = await toEdits();

    await fireEvent.click(
      within(editForm).getByRole("button", { name: "360°回転" }),
    );
    edit.relay(pic.id);

    // TurnaroundPanel is rendered right inside /edit's right pane with angle labels and shelf save
    const taPanel = await screen.findByLabelText("360度ターンアラウンド一覧");
    await waitFor(() => expect(taPanel.textContent).toContain("120°"));
    const saveBtns =
      taPanel.querySelectorAll<HTMLButtonElement>("[data-save-frame]");
    expect(saveBtns.length).toBe(3);
    await fireEvent.click(saveBtns[1]);
    await waitFor(() =>
      expect(
        desk.sent.some(
          (one) => one.path === "/api/turnarounds/50/frames/1/save",
        ),
      ).toBe(true),
    );
    expect(await within(taPanel).findByText(/棚へ保存しました/)).toBeTruthy();

    // Create a new turnaround with custom frame count, cutout, and seed
    await fireEvent.click(
      within(editForm).getByRole("button", { name: /16枚/ }),
    );
    await fireEvent.input(within(editForm).getByLabelText("seed"), {
      target: { value: "777" },
    });
    await fireEvent.click(
      within(editForm).getByLabelText(/BEN3 で事前に背景を切り抜く/),
    );
    await fireEvent.click(
      within(editForm).getByRole("button", { name: "360°回転を作成" }),
    );

    await waitFor(() =>
      expect(
        desk.sent.find((one) => one.path === "/api/turnarounds")?.body,
      ).toEqual({
        picture: pic.id,
        frame_count: 16,
        cutout: true,
        run_vggt: false,
        seed: 777,
      }),
    );
  });

  it("submits SDXL img2img directly from /edit 差分作成 mode with steps and cfg overrides", async () => {
    const desk = new FakeDesk();
    const pic = desk.shelved("gacha", { width: 1024, height: 1024 });
    await opened(desk);
    const editForm = await toEdits();

    await fireEvent.click(
      within(editForm).getByRole("button", { name: "差分作成" }),
    );
    edit.relay(pic.id);

    await fireEvent.input(within(editForm).getByLabelText("プロンプト"), {
      target: { value: "1girl, evening light" },
    });
    await fireEvent.input(within(editForm).getByLabelText("ステップ数"), {
      target: { value: "35" },
    });
    await fireEvent.input(within(editForm).getByLabelText("CFG"), {
      target: { value: "6.5" },
    });
    await fireEvent.click(
      within(editForm).getByRole("button", { name: "差分を作る" }),
    );

    await waitFor(() =>
      expect(
        desk.sent.find((one) => one.path === "/api/img2img")?.body,
      ).toMatchObject({
        picture: pic.id,
        model: "tall-xl",
        positive: "1girl, evening light",
        steps: 35,
        cfg: 6.5,
      }),
    );
  });

  it("supports custom output width/height in 指示編集 and steps/cfg in GachaForm, and removes TurnaroundPanel from PosesScreen", async () => {
    const desk = new FakeDesk();
    const pic = desk.shelved("gacha");
    await opened(desk);

    // GachaForm steps & cfg overrides
    const gachaForm = screen.getByRole("form", { name: "ガチャ" });
    await fireEvent.input(within(gachaForm).getByLabelText("プロンプト"), {
      target: { value: "a quiet harbor" },
    });
    await fireEvent.input(within(gachaForm).getByLabelText("ステップ数"), {
      target: { value: "24" },
    });
    await fireEvent.input(within(gachaForm).getByLabelText("CFG"), {
      target: { value: "4.5" },
    });
    await fireEvent.click(
      within(gachaForm).getByRole("button", { name: "ガチャを回す" }),
    );
    await waitFor(() =>
      expect(
        desk.sent.find((one) => one.path === "/api/gachas")?.body,
      ).toMatchObject({
        positive: "a quiet harbor",
        steps: 24,
        cfg: 4.5,
      }),
    );

    // Instruction-edit mode width & height overrides
    const editForm = await toEdits();
    edit.relay(pic.id);
    await fireEvent.input(within(editForm).getByLabelText("指示"), {
      target: { value: "make it snow" },
    });
    await fireEvent.input(within(editForm).getByLabelText("幅"), {
      target: { value: "832" },
    });
    await fireEvent.input(within(editForm).getByLabelText("高さ"), {
      target: { value: "1216" },
    });
    await fireEvent.click(
      within(editForm).getByRole("button", { name: "加工する" }),
    );
    await waitFor(() =>
      expect(
        desk.sent.find((one) => one.path === "/api/edits")?.body,
      ).toMatchObject({
        inputs: [pic.id],
        prompt: "make it snow",
        width: 832,
        height: 1216,
      }),
    );

    // PosesScreen no longer embeds TurnaroundPanel
    cleanup();
    render(PosesScreen);
    expect(screen.queryByLabelText("360度ターンアラウンド一覧")).toBeNull();
  });
});
