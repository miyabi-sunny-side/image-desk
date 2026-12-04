import { describe, expect, it } from "vitest";

import { completing, shortcuts, action, editable, type KeyLike } from "./keys";

function key(name: string, more: Partial<KeyLike> = {}): KeyLike {
  return {
    key: name,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    repeat: false,
    isComposing: false,
    ...more,
  };
}

describe("the keys of the page", () => {
  it("moves among the cells by the arrows and by h j k l, and acts on the one in focus", () => {
    const moves = [
      ["ArrowLeft", "left"],
      ["h", "left"],
      ["ArrowRight", "right"],
      ["l", "right"],
      ["ArrowUp", "up"],
      ["k", "up"],
      ["ArrowDown", "down"],
      ["j", "down"],
      ["f", "final"],
      ["i", "prompt"],
      ["?", "help"],
    ];
    for (const [name, wanted] of moves) {
      expect(action(key(name), "list"), name).toBe(wanted);
    }
    expect(action(key("x"), "list")).toBeNull();
    expect(action(key("Enter"), "list")).toBeNull();
  });

  it("goes to the candidate before and after, and asks for the finished one, in the viewer", () => {
    for (const name of ["ArrowLeft", "h", "ArrowUp", "k"]) {
      expect(action(key(name), "viewer"), name).toBe("previous");
    }
    for (const name of ["ArrowRight", "l", "ArrowDown", "j"]) {
      expect(action(key(name), "viewer"), name).toBe("next");
    }
    expect(action(key("f"), "viewer")).toBe("final");
    expect(action(key("i"), "viewer")).toBeNull();
  });

  it("draws from a field with Ctrl or Command and Enter, and leaves it with Escape", () => {
    expect(action(key("Enter", { ctrlKey: true }), "field")).toBe("submit");
    expect(action(key("Enter", { metaKey: true }), "field")).toBe("submit");
    expect(action(key("Enter"), "field")).toBeNull();
    expect(action(key("Escape"), "field")).toBe("leave");
    expect(action(key("j"), "field")).toBeNull();
  });

  it("leaves keys with Ctrl, Alt or Command, and what an IME composes, to the browser", () => {
    expect(action(key("j", { ctrlKey: true }), "list")).toBeNull();
    expect(action(key("l", { metaKey: true }), "list")).toBeNull();
    expect(action(key("ArrowLeft", { altKey: true }), "list")).toBeNull();
    expect(action(key("ArrowLeft", { shiftKey: true }), "list")).toBeNull();
    expect(action(key("j", { isComposing: true }), "list")).toBeNull();
    expect(action(key("Escape", { isComposing: true }), "field")).toBeNull();
    expect(
      action(key("Enter", { ctrlKey: true, isComposing: true }), "field"),
    ).toBeNull();
  });

  it("does not ask for a finished picture or toggle the help by a held key", () => {
    expect(action(key("f", { repeat: true }), "list")).toBeNull();
    expect(action(key("f", { repeat: true }), "viewer")).toBeNull();
    expect(action(key("?", { repeat: true }), "list")).toBeNull();
    expect(action(key("j", { repeat: true }), "list")).toBe("down");
  });

  it("tells the fields that take the keys typed", () => {
    const made = (html: string) => {
      const holder = document.createElement("div");
      holder.innerHTML = html;
      return holder.firstElementChild;
    };
    for (const html of [
      "<textarea></textarea>",
      "<input>",
      '<input type="number">',
      "<select></select>",
      '<div contenteditable="true"></div>',
    ]) {
      expect(editable(made(html)), html).toBe(true);
    }
    for (const html of [
      "<button></button>",
      '<input type="checkbox">',
      '<input type="radio">',
      "<a href='/'></a>",
    ]) {
      expect(editable(made(html)), html).toBe(false);
    }
    expect(editable(null)).toBe(false);
  });

  it("lists every key it acts on for the help, each once where it acts", () => {
    for (const mac of [false, true]) {
      const all = shortcuts(mac);
      const groups = new Set(all.map((shortcut) => shortcut.group));
      for (const group of groups) {
        const listed = all
          .filter((shortcut) => shortcut.group === group)
          .flatMap((shortcut) => shortcut.keys);
        expect(new Set(listed).size, group).toBe(listed.length);
      }
      const keys = all.flatMap((shortcut) => shortcut.keys);
      for (const name of ["h", "j", "k", "l", "f", "i", "?", "Esc", "Tab"]) {
        expect(keys, name).toContain(name);
      }
      expect(keys).toContain(mac ? "⌥⌘↑" : "Ctrl+↑");
    }
  });
});

describe("the keys of a prompt field", () => {
  it("move among the candidates, choose and close while the list is open", () => {
    const open = (name: string, more: Partial<KeyLike> = {}) =>
      completing(key(name, more), true, false);
    expect(open("ArrowDown")).toBe("next");
    expect(open("ArrowUp")).toBe("previous");
    expect(open("ArrowDown", { ctrlKey: true })).toBe("next");
    expect(open("ArrowUp", { ctrlKey: true })).toBe("previous");
    expect(open("j", { ctrlKey: true })).toBe("next");
    expect(open("k", { ctrlKey: true })).toBe("previous");
    expect(open("Enter")).toBe("choose");
    expect(open("Tab")).toBe("choose");
    expect(open("Escape")).toBe("close");
    // Ctrl+Enter draws, a letter is typed, Shift+Tab leaves the field
    expect(open("Enter", { ctrlKey: true })).toBeNull();
    expect(open("j")).toBeNull();
    expect(open("Tab", { shiftKey: true })).toBeNull();
    // the Control of macOS moves as Ctrl does
    expect(completing(key("j", { ctrlKey: true }), true, true)).toBe("next");
  });

  it("leave every key to an IME that composes", () => {
    for (const name of ["Enter", "Tab", "ArrowDown", "Escape"]) {
      expect(
        completing(key(name, { isComposing: true }), true, false),
        name,
      ).toBeNull();
    }
  });

  it("weigh the item at the caret while no list is open, by keys of each system", () => {
    const shut = (name: string, more: Partial<KeyLike>, mac: boolean) =>
      completing(key(name, more), false, mac);
    expect(shut("ArrowUp", { ctrlKey: true }, false)).toBe("heavier");
    expect(shut("ArrowDown", { ctrlKey: true }, false)).toBe("lighter");
    expect(shut("ArrowUp", { altKey: true, metaKey: true }, true)).toBe(
      "heavier",
    );
    expect(shut("ArrowDown", { altKey: true, metaKey: true }, true)).toBe(
      "lighter",
    );
    // the Control+arrows of macOS are the system's
    expect(shut("ArrowUp", { ctrlKey: true }, true)).toBeNull();
    expect(shut("ArrowUp", {}, false)).toBeNull();
    expect(shut("Enter", {}, false)).toBeNull();
    expect(
      shut("ArrowUp", { ctrlKey: true, repeat: true }, false),
      "held",
    ).toBe("heavier");
  });
});
