import { describe, expect, it } from "vitest";

import { menuPoint, placeMenu } from "./contextMenu";

describe("placeMenu", () => {
  // a menu 200 by 300 in a window 1280 by 720, 8 kept clear at each edge
  const place = (x: number, y: number) => placeMenu(x, y, 200, 300, 1280, 720);

  it("opens from the pointer, right and down, where the window has the room", () => {
    expect(place(100, 100)).toEqual({ left: 100, top: 100, maxHeight: 704 });
  });

  it("opens back from the pointer at each edge it would pass, at the four corners", () => {
    expect(place(4, 4), "the top left").toMatchObject({ left: 8, top: 8 });
    expect(place(1270, 10), "the top right").toMatchObject({
      left: 1070,
      top: 10,
    });
    expect(place(10, 700), "the bottom left").toMatchObject({
      left: 10,
      top: 400,
    });
    expect(place(1270, 700), "the bottom right").toMatchObject({
      left: 1070,
      top: 400,
    });
  });

  it("ends at the clear edge exactly, and turns back a pixel past it", () => {
    expect(place(1072, 412)).toMatchObject({ left: 1072, top: 412 });
    expect(place(1073, 413)).toMatchObject({ left: 873, top: 113 });
  });

  it("stays within the window where neither side of the pointer has the room", () => {
    expect(placeMenu(160, 200, 300, 380, 320, 400)).toEqual({
      left: 12,
      top: 12,
      maxHeight: 384,
    });
  });

  it("is as high as the window lets it be, to scroll within, when it is higher", () => {
    expect(placeMenu(100, 100, 200, 900, 1280, 400)).toEqual({
      left: 100,
      top: 8,
      maxHeight: 384,
    });
    // a menu wider than the window begins at its clear edge
    expect(placeMenu(100, 100, 400, 100, 320, 400).left).toBe(8);
  });

  it("keeps clear of the edges by what it is told", () => {
    expect(placeMenu(1270, 700, 200, 300, 1280, 720, 16)).toEqual({
      left: 1070,
      top: 400,
      maxHeight: 688,
    });
  });
});

describe("menuPoint", () => {
  const box = () => ({ left: 100, top: 200, width: 60, height: 40 });
  const pointer = (shiftKey: boolean) => ({
    type: "contextmenu",
    shiftKey,
    clientX: 310,
    clientY: 420,
  });
  const key = (name: string, shiftKey = false) => ({
    type: "keydown",
    key: name,
    shiftKey,
  });

  it("is where the pointer asked, and nowhere with Shift, which leaves the browser its own menu", () => {
    expect(menuPoint(pointer(false), box)).toEqual({ x: 310, y: 420 });
    expect(menuPoint(pointer(true), box)).toBeNull();
  });

  it("is the middle of the cell for the menu key and for Shift+F10, and nowhere for another key or with Ctrl/Alt/Meta/IME", () => {
    expect(menuPoint(key("ContextMenu"), box)).toEqual({ x: 130, y: 220 });
    expect(menuPoint(key("F10", true), box)).toEqual({ x: 130, y: 220 });
    expect(menuPoint(key("F10"), box)).toBeNull();
    expect(menuPoint(key("Enter"), box)).toBeNull();
    for (const more of [
      { ctrlKey: true },
      { metaKey: true },
      { altKey: true },
      { isComposing: true },
    ]) {
      expect(
        menuPoint({ ...key("ContextMenu"), ...more }, box),
        `ContextMenu ${JSON.stringify(more)}`,
      ).toBeNull();
      expect(
        menuPoint({ ...key("F10", true), ...more }, box),
        `Shift+F10 ${JSON.stringify(more)}`,
      ).toBeNull();
    }
  });
});
