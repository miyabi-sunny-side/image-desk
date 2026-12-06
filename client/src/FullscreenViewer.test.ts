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
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { go } from "./lib/router.svelte";
import { showTab } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
  await screen.findByRole("combobox", { name: "モデル" });
}

function finalCells(): HTMLElement[] {
  return [
    ...document.querySelectorAll<HTMLElement>(
      '[data-region="finals"] [data-cell]',
    ),
  ];
}

function key(name: string, more: KeyboardEventInit = {}) {
  const target = document.activeElement ?? document.body;
  return fireEvent.keyDown(target, { key: name, ...more });
}

describe("FinalViewer fullscreen mode", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
    form.refused = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("opens portaled fullscreen overlay distinct from actual-size zoom, steps with keys, and exits via Escape or corner button with focus restore", async () => {
    const desk = new FakeDesk();
    const first = desk.shelved("gacha");
    const second = desk.shelved("gacha");
    const third = desk.shelved("gacha");
    await opened(desk);
    await showTab("最近の棚");
    await waitFor(() => expect(finalCells()).toHaveLength(3));

    // Shelf lists newest first: [third, second, first]
    await fireEvent.click(finalCells()[0]);
    const viewer = await screen.findByRole("dialog", { name: "本番 1/3" });

    // Actual-size zoom and fullscreen buttons are distinct in label and icon
    const wholeBtn = within(viewer).getByRole("button", { name: "原寸" });
    const enterBtn = within(viewer).getByRole("button", { name: "全画面表示" });
    expect(wholeBtn).not.toBe(enterBtn);
    expect(wholeBtn.innerHTML).not.toBe(enterBtn.innerHTML);
    expect(enterBtn.getAttribute("aria-pressed")).toBe("false");

    // Enter fullscreen viewing mode
    await fireEvent.click(enterBtn);
    const overlay = await screen.findByRole("dialog", {
      name: "本番 1/3 全画面表示",
    });
    expect(overlay.parentElement).toBe(document.body);
    expect(overlay.getAttribute("aria-modal")).toBe("true");
    // Stacked after the normal viewer modal
    const modals = [
      ...document.querySelectorAll<HTMLElement>('[aria-modal="true"]'),
    ];
    expect(modals).toEqual([viewer, overlay]);

    // Shows the image with checker class and only the corner exit button (no toolbar or recipe)
    const img = overlay.querySelector<HTMLImageElement>("img");
    expect(img).not.toBeNull();
    expect(img?.classList.contains("checker")).toBe(true);
    expect(img?.getAttribute("src")).toBe(`/api/finals/${third.id}/picture`);
    const exitBtn = within(overlay).getByRole("button", {
      name: "全画面を閉じる",
    });
    expect(within(overlay).getAllByRole("button")).toEqual([exitBtn]);
    expect(within(overlay).queryByRole("link", { name: "保存" })).toBeNull();

    // Focus moves to the exit button and Tab stays trapped inside the overlay
    expect(document.activeElement).toBe(exitBtn);
    await key("Tab");
    expect(document.activeElement).toBe(exitBtn);
    await key("Tab", { shiftKey: true });
    expect(document.activeElement).toBe(exitBtn);

    // Step forward with ArrowRight and 'l', staying in fullscreen
    await key("ArrowRight");
    await waitFor(() =>
      expect(overlay.getAttribute("aria-label")).toBe("本番 2/3 全画面表示"),
    );
    expect(overlay.querySelector("img")?.getAttribute("src")).toBe(
      `/api/finals/${second.id}/picture`,
    );
    expect(document.activeElement).toBe(exitBtn);

    await key("l");
    await waitFor(() =>
      expect(overlay.getAttribute("aria-label")).toBe("本番 3/3 全画面表示"),
    );
    expect(overlay.querySelector("img")?.getAttribute("src")).toBe(
      `/api/finals/${first.id}/picture`,
    );

    // Step backward with ArrowLeft and 'h', staying in fullscreen
    await key("ArrowLeft");
    await waitFor(() =>
      expect(overlay.getAttribute("aria-label")).toBe("本番 2/3 全画面表示"),
    );
    expect(overlay.querySelector("img")?.getAttribute("src")).toBe(
      `/api/finals/${second.id}/picture`,
    );

    await key("h");
    await waitFor(() =>
      expect(overlay.getAttribute("aria-label")).toBe("本番 1/3 全画面表示"),
    );
    expect(overlay.querySelector("img")?.getAttribute("src")).toBe(
      `/api/finals/${third.id}/picture`,
    );

    // Move to second picture then exit fullscreen via Escape: normal viewer stays open on second
    await key("ArrowRight");
    await waitFor(() =>
      expect(overlay.getAttribute("aria-label")).toBe("本番 2/3 全画面表示"),
    );
    await key("Escape");
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: /全画面表示$/ })).toBeNull(),
    );
    const remainingViewer = screen.getByRole("dialog", { name: "本番 2/3" });
    expect(remainingViewer).toBe(viewer);
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(remainingViewer).getByRole("button", { name: "全画面表示" }),
      ),
    );

    // Re-enter fullscreen and exit via clicking the corner exit button
    await fireEvent.click(
      within(remainingViewer).getByRole("button", { name: "全画面表示" }),
    );
    const reopened = await screen.findByRole("dialog", {
      name: "本番 2/3 全画面表示",
    });
    await fireEvent.click(
      within(reopened).getByRole("button", { name: "全画面を閉じる" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: /全画面表示$/ })).toBeNull(),
    );
    expect(screen.getByRole("dialog", { name: "本番 2/3" })).toBe(viewer);
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(viewer).getByRole("button", { name: "全画面表示" }),
      ),
    );

    // Second Escape closes the normal viewer itself
    await key("Escape");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("handles stepping through non-done pictures in fullscreen without breaking and restores valid focus on exit", async () => {
    const desk = new FakeDesk();
    const olderDone = desk.shelved("gacha");
    const running = desk.shelved("gacha", { state: "running" });
    const newerDone = desk.shelved("gacha");
    await opened(desk);
    await showTab("最近の棚");
    await waitFor(() => expect(finalCells()).toHaveLength(3));

    // Open newest (done), enter fullscreen, step onto running picture
    await fireEvent.click(finalCells()[0]);
    const viewer = await screen.findByRole("dialog", { name: "本番 1/3" });
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "全画面表示" }),
    );
    const overlay = await screen.findByRole("dialog", {
      name: "本番 1/3 全画面表示",
    });
    expect(overlay.querySelector("img")?.getAttribute("src")).toBe(
      `/api/finals/${newerDone.id}/picture`,
    );

    // Step to running picture: no broken img, status shown, stays in fullscreen
    await key("ArrowRight");
    await waitFor(() =>
      expect(overlay.getAttribute("aria-label")).toBe("本番 2/3 全画面表示"),
    );
    expect(overlay.querySelector("img")).toBeNull();
    expect(overlay.textContent).toContain("生成中");

    // Can keep stepping right to the older done picture
    await key("ArrowRight");
    await waitFor(() =>
      expect(overlay.getAttribute("aria-label")).toBe("本番 3/3 全画面表示"),
    );
    expect(overlay.querySelector("img")?.getAttribute("src")).toBe(
      `/api/finals/${olderDone.id}/picture`,
    );

    // Step back to running picture and exit fullscreen via Escape: focus lands in normal viewer
    await key("ArrowLeft");
    await waitFor(() =>
      expect(overlay.getAttribute("aria-label")).toBe("本番 2/3 全画面表示"),
    );
    await key("Escape");
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: /全画面表示$/ })).toBeNull(),
    );
    const remainingViewer = screen.getByRole("dialog", { name: "本番 2/3" });
    await waitFor(() =>
      expect(remainingViewer.contains(document.activeElement)).toBe(true),
    );
    void running;
  });

  it("stacks KeysModal above fullscreen and removes portaled fullscreen overlay on unmount", async () => {
    const desk = new FakeDesk();
    desk.shelved("gacha");
    await opened(desk);
    await showTab("最近の棚");
    await waitFor(() => expect(finalCells()).toHaveLength(1));

    await fireEvent.click(finalCells()[0]);
    const viewer = await screen.findByRole("dialog", { name: "本番 1/1" });
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "全画面表示" }),
    );
    const overlay = await screen.findByRole("dialog", {
      name: "本番 1/1 全画面表示",
    });
    const exitBtn = within(overlay).getByRole("button", {
      name: "全画面を閉じる",
    });

    // Open KeysModal with '?' on top of fullscreen
    await key("?");
    const help = await screen.findByRole("dialog", { name: "キー操作" });
    expect([
      ...document.querySelectorAll<HTMLElement>('[aria-modal="true"]'),
    ]).toEqual([viewer, overlay, help]);

    // First Escape closes only KeysModal and restores focus to fullscreen exit button
    await key("Escape");
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "キー操作" })).toBeNull(),
    );
    expect(screen.getByRole("dialog", { name: "本番 1/1 全画面表示" })).toBe(
      overlay,
    );
    await waitFor(() => expect(document.activeElement).toBe(exitBtn));

    // Unmounting while fullscreen is open cleans up document.body
    cleanup();
    expect(document.querySelectorAll('[aria-modal="true"]')).toHaveLength(0);
    expect(document.querySelectorAll("[data-fullscreen-viewer]")).toHaveLength(
      0,
    );
  });
});
