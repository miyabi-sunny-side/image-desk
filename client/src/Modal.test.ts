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
import { go } from "./lib/router.svelte";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(dictionary.state).toBe("ready"));
  await waitFor(() => expect(loras.state).toBe("ready"));
}

function assertPortaledDirectChild(dialog: HTMLElement) {
  expect(dialog.closest(".side")).toBeNull();
  expect(dialog.parentElement).toBe(document.body);
  const scrim = dialog.previousElementSibling as HTMLElement | null;
  expect(scrim).not.toBeNull();
  expect(scrim?.classList.contains("scrim")).toBe(true);
  expect(scrim?.parentElement).toBe(document.body);
}

describe("Modal portal", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
    edit.draft = {
      model: null,
      also: [],
      inputs: [],
      prompt: "",
      count: 1,
      seed: null,
    };
    edit.errors = {};
    edit.note = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    panels.history = false;
    panels.saving = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("renders LoraPicker, PresetPicker, and saved pose modals opened from GachaForm directly under document.body outside .side and cleans up on close", async () => {
    const desk = new FakeDesk();
    desk.lora({
      name: "sea_view",
      title: "Sea View Style",
      family: "sdxl",
      strength: 0.7,
    });
    desk.sets = [
      {
        id: 1,
        label: "バストアップ",
        reading: "ばすとあっぷ",
        body: "upper body",
        category: "composition",
      },
    ];
    desk.poses = [
      {
        id: 10,
        name: "立ちポーズ",
        reading: "たちぽーず",
        pose_json: null,
        tags: "standing",
        openpose_image: null,
        depth_image: null,
        normal_image: null,
        preview_image: null,
        created: 1_700_000_000,
        updated: 1_700_000_000,
      },
    ];

    await opened(desk);
    const side = document.querySelector("aside.side") as HTMLElement;
    expect(side).toBeTruthy();

    // Switch to SDXL so ControlNet / saved pose picker is also available.
    const modelSelect = await screen.findByRole("combobox", { name: "モデル" });
    await fireEvent.change(modelSelect, { target: { value: "tall-xl" } });

    // 1. LoraPicker opened from left column
    await fireEvent.click(within(side).getByRole("button", { name: "LoRA" }));
    const loraDialog = await screen.findByRole("dialog", {
      name: "LoRA を選ぶ",
    });
    assertPortaledDirectChild(loraDialog);
    expect(loraDialog.contains(document.activeElement)).toBe(true);
    await fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "LoRA を選ぶ" })).toBeNull(),
    );
    expect(document.body.querySelectorAll(".scrim")).toHaveLength(0);

    // 2. PresetPicker opened from left column
    await fireEvent.click(
      within(side).getByRole("button", { name: "プリセット" }),
    );
    const presetDialog = await screen.findByRole("dialog", {
      name: "プリセット",
    });
    assertPortaledDirectChild(presetDialog);
    expect(presetDialog.contains(document.activeElement)).toBe(true);
    const presetScrim = presetDialog.previousElementSibling as HTMLElement;
    await fireEvent.click(presetScrim);
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "プリセット" })).toBeNull(),
    );
    expect(document.body.querySelectorAll(".scrim")).toHaveLength(0);

    // 3. Saved pose modal opened from ControlNetPanel inside left column
    await fireEvent.click(
      within(side).getByRole("button", { name: "保存済みポーズから選ぶ" }),
    );
    const poseDialog = await screen.findByRole("dialog", {
      name: "保存済みポーズから選ぶ",
    });
    assertPortaledDirectChild(poseDialog);
    expect(poseDialog.contains(document.activeElement)).toBe(true);
    await fireEvent.click(
      within(poseDialog).getByRole("button", { name: "閉じる" }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "保存済みポーズから選ぶ" }),
      ).toBeNull(),
    );
    expect(document.body.querySelectorAll(".scrim")).toHaveLength(0);
  });

  it("stacks multiple portaled modals in open order with topmost Escape, focus trap, and per-modal cleanup", async () => {
    const desk = new FakeDesk();
    desk.lora({
      name: "sea_view",
      title: "Sea View Style",
      family: "sdxl",
      strength: 0.7,
    });
    await opened(desk);

    // Open first modal from GachaForm (LoraPicker)
    await fireEvent.click(screen.getByRole("button", { name: "LoRA" }));
    const first = await screen.findByRole("dialog", { name: "LoRA を選ぶ" });
    assertPortaledDirectChild(first);

    // Move focus to close button (non-editable) and open second modal (KeysModal via '?')
    const firstClose = within(first).getByRole("button", { name: "閉じる" });
    firstClose.focus();
    await fireEvent.keyDown(window, { key: "?" });
    const second = await screen.findByRole("dialog", { name: "キー操作" });
    assertPortaledDirectChild(second);

    // Open order in document.body: [scrim1, first, scrim2, second]
    const openModals = [
      ...document.querySelectorAll<HTMLElement>('[aria-modal="true"]'),
    ];
    expect(openModals).toEqual([first, second]);
    const bodyChildren = [...document.body.children];
    const firstScrim = first.previousElementSibling as HTMLElement;
    const secondScrim = second.previousElementSibling as HTMLElement;
    expect(bodyChildren.indexOf(firstScrim)).toBeLessThan(
      bodyChildren.indexOf(first),
    );
    expect(bodyChildren.indexOf(first)).toBeLessThan(
      bodyChildren.indexOf(secondScrim),
    );
    expect(bodyChildren.indexOf(secondScrim)).toBeLessThan(
      bodyChildren.indexOf(second),
    );

    // Focus stays trapped inside the topmost modal on Tab / Shift+Tab
    expect(second.contains(document.activeElement)).toBe(true);
    await fireEvent.keyDown(window, { key: "Tab" });
    expect(second.contains(document.activeElement)).toBe(true);
    await fireEvent.keyDown(window, { key: "Tab", shiftKey: true });
    expect(second.contains(document.activeElement)).toBe(true);

    // Escape closes only the topmost modal
    await fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "キー操作" })).toBeNull(),
    );
    expect(screen.getByRole("dialog", { name: "LoRA を選ぶ" })).toBe(first);
    expect(document.body.querySelectorAll(".scrim")).toHaveLength(1);

    // Second Escape closes the first modal and removes all scrims
    await fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "LoRA を選ぶ" })).toBeNull(),
    );
    expect(document.body.querySelectorAll(".scrim")).toHaveLength(0);
    expect(document.querySelectorAll('[aria-modal="true"]')).toHaveLength(0);
  });

  it("removes portaled scrim and dialog from document.body when unmounted while open", async () => {
    const desk = new FakeDesk();
    await opened(desk);

    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    const dialog = await screen.findByRole("dialog", { name: "プリセット" });
    assertPortaledDirectChild(dialog);

    cleanup();
    expect(document.querySelectorAll('[aria-modal="true"]')).toHaveLength(0);
    expect(document.body.querySelectorAll(".scrim")).toHaveLength(0);
  });
});
