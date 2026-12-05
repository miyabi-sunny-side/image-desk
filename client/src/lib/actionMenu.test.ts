import { describe, expect, it } from "vitest";

import { menuKeyAction, stepped } from "./actionMenu";

describe("stepped", () => {
  it("goes on and back by the arrows and by j and k, stopping at the ends", () => {
    expect(stepped("ArrowDown", 0, 3)).toBe(1);
    expect(stepped("j", 1, 3)).toBe(2);
    expect(stepped("ArrowDown", 2, 3), "no going round").toBe(2);
    expect(stepped("ArrowUp", 2, 3)).toBe(1);
    expect(stepped("k", 1, 3)).toBe(0);
    expect(stepped("ArrowUp", 0, 3), "no going round").toBe(0);
  });

  it("goes to the first and the last by Home and End", () => {
    expect(stepped("Home", 2, 3)).toBe(0);
    expect(stepped("End", 0, 3)).toBe(2);
  });

  it("begins at an end from outside the choices", () => {
    expect(stepped("ArrowDown", -1, 3)).toBe(0);
    expect(stepped("ArrowUp", -1, 3)).toBe(0);
  });

  it("moves nothing for another key", () => {
    expect(stepped("Enter", 1, 3)).toBeNull();
    expect(stepped("ArrowLeft", 1, 3)).toBeNull();
  });
});

describe("menuKeyAction", () => {
  const key = (name: string, more: Record<string, boolean> = {}) => ({
    key: name,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    isComposing: false,
    ...more,
  });

  it("steps, closes on Escape/Tab, and blocks horizontal arrows without modifiers", () => {
    expect(menuKeyAction(key("ArrowDown"), 0, 3)).toEqual({
      kind: "move",
      to: 1,
    });
    expect(menuKeyAction(key("k"), 2, 3)).toEqual({ kind: "move", to: 1 });
    expect(menuKeyAction(key("Escape"), 1, 3)).toEqual({ kind: "close" });
    expect(menuKeyAction(key("Tab"), 1, 3)).toEqual({ kind: "tab" });
    expect(menuKeyAction(key("Tab", { shiftKey: true }), 1, 3)).toEqual({
      kind: "tab",
    });
    expect(menuKeyAction(key("ArrowLeft"), 1, 3)).toEqual({ kind: "block" });
    expect(menuKeyAction(key("ArrowRight"), 1, 3)).toEqual({ kind: "block" });
  });

  it("ignores keys with Ctrl, Meta, Alt, or while composing", () => {
    for (const [name, more] of [
      ["k", { ctrlKey: true }],
      ["j", { ctrlKey: true }],
      ["ArrowLeft", { altKey: true }],
      ["ArrowRight", { altKey: true }],
      ["Escape", { metaKey: true }],
      ["ArrowDown", { isComposing: true }],
      ["j", { isComposing: true }],
    ] as const) {
      expect(
        menuKeyAction(key(name, { ...more }), 1, 3),
        `${name} ${JSON.stringify(more)}`,
      ).toBeNull();
    }
  });
});
