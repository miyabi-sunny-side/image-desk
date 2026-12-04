import { describe, expect, it } from "vitest";

import { finalLayout } from "./viewer";

describe("the viewer of a finished picture", () => {
  it("puts the picture beside what it was drawn from where that leaves it larger", () => {
    // a wide window: a landscape picture is as high as the window lets it be, beside
    expect(finalLayout(1280, 720, 1344, 768)).toEqual({
      beside: true,
      width: 861,
      height: 492,
      high: 492,
    });
    // a portrait one too
    expect(finalLayout(1280, 720, 1024, 1344).beside).toBe(true);
  });

  it("puts the picture above what it was drawn from where beside would leave it small", () => {
    // 768 wide: beside, a landscape picture would be 0.29 of its size
    const layout = finalLayout(768, 1024, 1344, 768);
    expect(layout.beside).toBe(false);
    expect(layout.width).toBe(700);
    expect(layout.width / 1344).toBeGreaterThan(0.5);
    expect(finalLayout(768, 1024, 1024, 1344).beside).toBe(false);
  });

  it("never puts it beside in a narrow window, and never draws it larger than it is", () => {
    // a picture a little larger above it stays beside its conditions: they need no scrolling
    expect(finalLayout(1000, 700, 1344, 768).beside).toBe(true);
    expect(finalLayout(1440, 900, 1344, 768).beside).toBe(true);
    expect(finalLayout(1000, 700, 1024, 1344).beside).toBe(true);
    for (const [width, height] of [
      [375, 812],
      [760, 1024],
    ]) {
      expect(finalLayout(width, height, 1024, 1024).beside).toBe(false);
    }
    expect(finalLayout(375, 812, 1024, 1024).width).toBe(307);
    const small = finalLayout(2560, 1600, 512, 512);
    expect([small.width, small.height]).toEqual([512, 512]);
  });

  it("leaves room for its controls above it when it is above", () => {
    const layout = finalLayout(375, 812, 1024, 1344);
    // the height of the window the dialog takes, less its head, its controls and its edges
    expect(layout.high).toBe(Math.floor(812 * 0.8 - 176));
    expect(layout.height).toBeLessThanOrEqual(layout.high);
  });

  it("leaves the room its controls take as they are laid out, where they take more than two rows", () => {
    const fewer = finalLayout(375, 700, 1024, 1344);
    const more = finalLayout(375, 700, 1024, 1344, 160);
    expect(more.high).toBe(Math.floor(700 * 0.8 - 84 - 160));
    expect(more.height).toBeLessThanOrEqual(more.high);
    expect(more.height).toBeLessThan(fewer.height);
    // they take two rows at least
    expect(finalLayout(375, 700, 1024, 1344, 40)).toEqual(fewer);
  });

  it("never shows the picture higher than the room it fits in, however the pixels round", () => {
    for (const [innerWidth, innerHeight] of [
      [1280, 800],
      [1440, 900],
      [1280, 720],
      [1024, 768],
      [768, 1024],
      [375, 812],
    ]) {
      for (const [width, height] of [
        [1024, 1344],
        [832, 1216],
        [1344, 768],
        [1024, 1024],
      ]) {
        const layout = finalLayout(innerWidth, innerHeight, width, height);
        const drawn = (layout.width * height) / width;
        expect(
          drawn,
          `${innerWidth}x${innerHeight} ${width}x${height}: ${JSON.stringify(layout)}`,
        ).toBeLessThanOrEqual(layout.high);
        expect(layout.height).toBeLessThanOrEqual(layout.high);
      }
    }
  });
});
