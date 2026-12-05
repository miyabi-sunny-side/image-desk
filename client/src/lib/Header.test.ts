import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import Header from "./Header.svelte";
import { THEME_STORAGE_KEY } from "./theme";

/** Screens for the header to lead to, two of them beside the name, and those opened. */
function listed() {
  const opened: string[] = [];
  const one = (label: string, more: object = {}) => ({
    label,
    current: false,
    onopen: () => opened.push(label),
    ...more,
  });
  const screens = [
    one("ガチャ", { href: "/", primary: true, current: true }),
    one("棚", { href: "/shelf", primary: true }),
    one("型と流れ", { group: "prompts" }),
    one("プロンプトセット", { group: "prompts" }),
    one("受信箱", { group: "pictures" }),
  ];
  return { screens, opened };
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

describe("Header menu and theme flow", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    delete document.documentElement.dataset.theme;
  });

  it("hamburger opens an anchored dropdown, not a dialog", async () => {
    render(Header);
    const hamburger = screen.getByRole("button", { name: "メニュー" });

    await fireEvent.click(hamburger);

    expect(screen.queryByRole("dialog", { name: "メニュー" })).toBeNull();
    expect(hamburger.getAttribute("aria-expanded")).toBe("true");
    const menu = screen.getByRole("navigation");
    expect(screen.getByRole("banner").contains(menu)).toBe(true);
    const first = menu.querySelector(":scope > :first-child");
    expect(first?.textContent?.trim()).toBe("テーマ設定");
    expect(screen.queryByText("トップ")).toBeNull();
  });

  it("the overlay stays out of the tab order", async () => {
    render(Header);
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));

    const overlay = screen.getByRole("button", { name: "メニューを閉じる" });
    expect(overlay.getAttribute("tabindex")).toBe("-1");
  });

  it("Escape and outside click close the dropdown and refocus", async () => {
    render(Header);
    const hamburger = screen.getByRole("button", { name: "メニュー" });

    await fireEvent.click(hamburger);
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("navigation")).toBeNull();
    expect(hamburger.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(hamburger);

    await fireEvent.click(hamburger);
    await fireEvent.click(
      screen.getByRole("button", { name: "メニューを閉じる" }),
    );
    expect(screen.queryByRole("navigation")).toBeNull();
  });

  it("offers the list of the keys after the theme, where the page has one", async () => {
    const onkeys = vi.fn();
    render(Header, { props: { onkeys } });
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
    const items = [
      ...screen.getByRole("navigation").querySelectorAll("button"),
    ];
    expect(items.map((item) => item.textContent?.trim())).toEqual([
      "テーマ設定",
      "キー操作",
    ]);

    await fireEvent.click(items[1]);
    expect(onkeys).toHaveBeenCalledWith(
      screen.getByRole("button", { name: "メニュー" }),
    );
    expect(screen.queryByRole("navigation")).toBeNull();
  });

  it("closes the menu when the keys leave it", async () => {
    render(Header, { props: { onkeys: vi.fn() } });
    const hamburger = screen.getByRole("button", { name: "メニュー" });
    await fireEvent.click(hamburger);
    const item = screen.getByRole("button", { name: "キー操作" });
    await fireEvent.focusOut(item, { relatedTarget: hamburger });
    expect(screen.getByRole("navigation"), "still within it").toBeTruthy();
    const outside = document.createElement("button");
    document.body.append(outside);
    await fireEvent.focusOut(item, { relatedTarget: outside });
    expect(screen.queryByRole("navigation")).toBeNull();
    outside.remove();
  });

  it("テーマ設定 opens the modal and choices apply without closing", async () => {
    render(Header);
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
    await fireEvent.click(screen.getByRole("button", { name: "テーマ設定" }));

    expect(screen.getByRole("dialog", { name: "テーマ設定" })).toBeTruthy();
    expect(screen.getAllByRole("radio")).toHaveLength(3);

    await fireEvent.click(screen.getByRole("radio", { name: "ライト" }));
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("light");
    expect(
      screen
        .getByRole("radio", { name: "ライト" })
        .getAttribute("aria-checked"),
    ).toBe("true");
    expect(screen.getByRole("radiogroup")).toBeTruthy();

    await fireEvent.click(screen.getByRole("radio", { name: "ダーク" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");
    expect(screen.getByRole("radiogroup")).toBeTruthy();

    await fireEvent.click(screen.getByRole("radio", { name: "自動" }));
    expect(document.documentElement.dataset.theme).toBeUndefined();
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBeNull();
    expect(screen.getByRole("radiogroup")).toBeTruthy();
  });

  it("Escape closes the theme modal and focus returns", async () => {
    render(Header);
    const hamburger = screen.getByRole("button", { name: "メニュー" });
    await fireEvent.click(hamburger);
    await fireEvent.click(screen.getByRole("button", { name: "テーマ設定" }));

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("radiogroup")).toBeNull();
    expect(document.activeElement).toBe(hamburger);
  });

  it("leads to the screens used day to day beside the name, the one shown marked", async () => {
    const { screens, opened } = listed();
    render(Header, { props: { screens } });
    const links = within(
      screen.getByRole("navigation", { name: "主要画面" }),
    ).getAllByRole("link");
    expect(
      links.map((link) => [
        link.textContent?.trim(),
        link.getAttribute("href"),
        link.getAttribute("aria-current"),
      ]),
    ).toEqual([
      ["ガチャ", "/", "page"],
      ["棚", "/shelf", null],
    ]);
    // a click shows the screen without loading the page anew
    expect(await kept(links[1])).toBe(true);
    expect(opened).toEqual(["棚"]);
    // with a modifier, or by another button, the click is the browser's (a new tab or window)
    for (const more of [
      { ctrlKey: true },
      { metaKey: true },
      { shiftKey: true },
      { button: 1 },
    ]) {
      expect(await kept(links[1], more), JSON.stringify(more)).toBe(false);
    }
    expect(opened).toEqual(["棚"]);
  });

  it("lists every screen in the menu: those beside the name first, marked to be left out of a wide window", async () => {
    const { screens, opened } = listed();
    render(Header, { props: { screens, onkeys: vi.fn() } });
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
    const items = [
      ...screen
        .getByRole("navigation", { name: "メニュー" })
        .querySelectorAll("button"),
    ];
    expect(
      items.map((item) => [
        item.textContent?.trim(),
        item.classList.contains("menu-primary"),
        item.classList.contains("apart"),
        item.getAttribute("aria-current"),
      ]),
    ).toEqual([
      ["テーマ設定", false, false, null],
      ["キー操作", false, false, null],
      ["ガチャ", true, true, "page"],
      ["棚", true, false, null],
      ["型と流れ", false, true, null],
      ["プロンプトセット", false, false, null],
      ["受信箱", false, true, null],
    ]);

    await fireEvent.click(items[3]);
    expect(opened).toEqual(["棚"]);
    expect(screen.queryByRole("navigation", { name: "メニュー" })).toBeNull();
  });

  it("has no list beside the name where no screen stands there", () => {
    render(Header, {
      props: {
        screens: [{ label: "設定", current: false, onopen: vi.fn() }],
      },
    });
    expect(screen.queryByRole("navigation", { name: "主要画面" })).toBeNull();
  });
});
