import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";

import Nav from "./Nav.svelte";
import type { Screen } from "./router.svelte";
import { THEME_STORAGE_KEY } from "./theme";

/** The screens of a window, wide or narrow, and those it was asked to show. */
function shown(wide: boolean, current: Screen = "gacha", inbox = 0) {
  const opened: string[] = [];
  render(Nav, {
    props: {
      wide,
      current,
      inbox,
      onopen: (to: Screen) => opened.push(to),
      onhome: () => opened.push("home"),
    },
  });
  return opened;
}

/** Clicks `link`, and tells whether the page kept the click from the browser (which is kept
 * from following the link here either way). */
async function kept(link: Element, more: MouseEventInit = {}) {
  let prevented = false;
  window.addEventListener(
    "click",
    (event) => {
      prevented = event.defaultPrevented;
      event.preventDefault();
    },
    { once: true },
  );
  await fireEvent.click(link, more);
  return prevented;
}

describe("the screens of the page", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    delete document.documentElement.dataset.theme;
  });

  it("shows a screen of the rail without loading the page anew, and leaves a click with a modifier to the browser", async () => {
    const opened = shown(true, "shelf");
    const rail = screen.getByRole("navigation", { name: "画面" });
    // no bar, and no button of a menu, in a wide window
    expect(screen.queryByRole("banner")).toBeNull();
    expect(screen.queryByRole("button", { name: "メニュー" })).toBeNull();
    const link = within(rail).getByRole("link", { name: "型と流れ" });
    expect(
      within(rail)
        .getByRole("link", { name: "棚" })
        .getAttribute("aria-current"),
    ).toBe("page");
    expect(link.getAttribute("aria-current")).toBeNull();

    expect(await kept(link)).toBe(true);
    expect(opened).toEqual(["templates"]);
    for (const more of [
      { ctrlKey: true },
      { metaKey: true },
      { shiftKey: true },
      { button: 1 },
    ]) {
      expect(await kept(link, more), JSON.stringify(more)).toBe(false);
    }
    expect(opened).toEqual(["templates"]);

    expect(
      await kept(within(rail).getByRole("link", { name: "image-desk" })),
    ).toBe(true);
    expect(opened).toEqual(["templates", "home"]);
  });

  it("tells how many wait in the inbox by its link, and nothing where none does", () => {
    shown(true, "gacha", 3);
    const link = screen.getByRole("link", { name: "受信箱（3）" });
    expect(link.querySelector(".count")?.textContent).toBe("3");
    cleanup();
    shown(true);
    expect(
      screen.getByRole("link", { name: "受信箱" }).querySelector(".count"),
    ).toBeNull();
  });

  it("keeps the screens of a narrow window in a drawer behind the button of its bar, every one a press away", async () => {
    const opened = shown(false, "edit", 2);
    expect(screen.queryByRole("navigation", { name: "画面" })).toBeNull();
    const bar = screen.getByRole("banner");
    const button = within(bar).getByRole("button", { name: "メニュー" });
    expect(button.getAttribute("aria-expanded")).toBe("false");

    await fireEvent.click(button);
    expect(button.getAttribute("aria-expanded")).toBe("true");
    const menu = screen.getByRole("navigation", { name: "メニュー" });
    expect(
      [...menu.querySelectorAll("a, button")].map((item) => [
        item.textContent?.replace(/\s+/g, " ").trim(),
        item.getAttribute("href"),
        item.getAttribute("aria-current"),
      ]),
    ).toEqual([
      ["ガチャ", "/", null],
      ["加工", "/edit", "page"],
      ["型と流れ", "/templates", null],
      ["棚", "/shelf", null],
      ["アルバム", "/album", null],
      ["受信箱 2", "/inbox", null],
      ["キャラクター", "/characters", null],
      ["ポーズ", "/poses", null],
      ["3Dモデル", "/models-3d", null],
      ["LoRA", "/loras", null],
      ["プロンプトセット", "/sets", null],
      ["テーマ", null, null],
      ["設定", "/settings", null],
    ]);
    // the keys go into it, on the screen shown
    expect(document.activeElement).toBe(
      within(menu).getByRole("link", { name: "加工" }),
    );

    await fireEvent.click(within(menu).getByRole("link", { name: "棚" }));
    expect(opened).toEqual(["shelf"]);
    expect(screen.queryByRole("navigation", { name: "メニュー" })).toBeNull();
  });

  it("closes the drawer by Escape, by a press outside it and when the keys leave it", async () => {
    shown(false);
    const button = screen.getByRole("button", { name: "メニュー" });
    const open = () => screen.queryByRole("navigation", { name: "メニュー" });

    await fireEvent.click(button);
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(open()).toBeNull();
    expect(document.activeElement, "the keys back on its button").toBe(button);

    await fireEvent.click(button);
    const outside = screen.getByRole("button", { name: "メニューを閉じる" });
    expect(outside.getAttribute("tabindex"), "out of the order of Tab").toBe(
      "-1",
    );
    await fireEvent.click(outside);
    expect(open()).toBeNull();

    await fireEvent.click(button);
    const item = within(open()!).getByRole("link", { name: "棚" });
    await fireEvent.focusOut(item, { relatedTarget: button });
    expect(open(), "still within it").toBeTruthy();
    const elsewhere = document.createElement("button");
    document.body.append(elsewhere);
    await fireEvent.focusOut(item, { relatedTarget: elsewhere });
    expect(open()).toBeNull();
    elsewhere.remove();
  });

  it.each([true, false])(
    "chooses the theme from a window that is wide (%s), applied without closing, the keys back where they were",
    async (wide) => {
      shown(wide);
      const opener = wide
        ? screen.getByRole("button", { name: "テーマ" })
        : screen.getByRole("button", { name: "メニュー" });
      if (!wide) {
        await fireEvent.click(opener);
      }
      await fireEvent.click(screen.getByRole("button", { name: "テーマ" }));
      expect(screen.getByRole("dialog", { name: "テーマ設定" })).toBeTruthy();
      expect(screen.queryByRole("navigation", { name: "メニュー" })).toBeNull();

      await fireEvent.click(screen.getByRole("radio", { name: "ライト" }));
      expect(document.documentElement.dataset.theme).toBe("light");
      expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("light");
      expect(screen.getByRole("radiogroup"), "still open").toBeTruthy();
      await fireEvent.click(screen.getByRole("radio", { name: "自動" }));
      expect(document.documentElement.dataset.theme).toBeUndefined();
      expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBeNull();

      await fireEvent.keyDown(window, { key: "Escape" });
      expect(screen.queryByRole("radiogroup")).toBeNull();
      expect(document.activeElement).toBe(opener);
    },
  );
});
