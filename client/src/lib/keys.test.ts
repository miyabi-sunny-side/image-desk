import { describe, expect, it } from "vitest";

import {
  ALL_GROUPS,
  completing,
  GROUPS,
  shortcuts,
  action,
  editable,
  typing,
  recalling,
  arranging,
  suppresses,
  type KeyLike,
} from "./keys";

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
      ["x", "select"],
      ["g", "gachas"],
      ["e", "edits"],
      ["s", "album"],
    ];
    for (const [name, wanted] of moves) {
      expect(action(key(name), "list"), name).toBe(wanted);
    }
    expect(action(key("x", { repeat: true }), "list")).toBeNull();
    expect(action(key("Escape"), "list")).toBe("unselect");
    expect(action(key("z"), "list")).toBeNull();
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
    expect(action(key("a"), "viewer")).toBe("relay");
    expect(action(key("s"), "viewer")).toBe("album");
    // the labels with Shift and l, in the list and in the viewer: l alone moves
    expect(action(key("L", { shiftKey: true }), "list")).toBe("label");
    expect(action(key("L", { shiftKey: true }), "viewer")).toBe("label");
    expect(action(key("l"), "list")).toBe("right");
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

  it("tells the keys of the desk shown: the edits name their instruction and their asking", () => {
    const told = (desk: "gacha" | "edit", key: string) =>
      shortcuts(false, desk).find(
        (shortcut) => shortcut.group === "入力" && shortcut.keys.includes(key),
      )?.description;
    expect(told("gacha", "i")).toBe("プロンプトへ");
    expect(told("edit", "i")).toBe("指示へ");
    expect(told("gacha", "Ctrl+Enter")).toBe("回す（一覧が出ていても）");
    expect(told("edit", "Ctrl+Enter")).toBe("加工する（一覧が出ていても）");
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

describe("the keys listed on each screen", () => {
  const on = (screen: keyof typeof GROUPS) =>
    shortcuts(false, screen === "edit" ? "edit" : "gacha")
      .filter((shortcut) => GROUPS[screen].includes(shortcut.group))
      .flatMap((shortcut) => shortcut.keys);

  it("tell the keys of the album wherever cells of the shelf are", () => {
    for (const screen of ["gacha", "edit", "shelf", "album"] as const) {
      expect(on(screen), screen).toEqual(
        expect.arrayContaining(["s", "Shift+L"]),
      );
    }
  });

  it("tell the keys that arrange where pictures or steps are arranged", () => {
    for (const screen of ["edit", "characters", "templates"] as const) {
      expect(on(screen), screen).toEqual(
        expect.arrayContaining(["Shift+↑", "Shift+↓", "Delete"]),
      );
    }
    expect(on("gacha")).not.toContain("Delete");
  });

  it("includes list keys for album, history keys for models3d, and all groups in ALL_GROUPS", () => {
    expect(GROUPS.album).toContain("一覧");
    expect(GROUPS.models3d).toContain("履歴");
    const everyGroup = new Set(shortcuts(false).map((s) => s.group));
    expect(new Set(ALL_GROUPS)).toEqual(everyGroup);
    expect(ALL_GROUPS.length).toBe(everyGroup.size);
  });

  it("name the button of the viewer as it is named", () => {
    expect(
      shortcuts(false).find(
        (shortcut) =>
          shortcut.group === "拡大中" && shortcut.keys.includes("a"),
      )?.description,
    ).toContain("「使う」");
  });
});

describe("the keys of a picture of a list", () => {
  it("move it with Shift and an arrow or h j k l, and take it off with Delete or Backspace", () => {
    for (const name of ["ArrowUp", "ArrowLeft", "K", "H"]) {
      expect(arranging(key(name, { shiftKey: true })), name).toBe("earlier");
    }
    for (const name of ["ArrowDown", "ArrowRight", "J", "L"]) {
      expect(arranging(key(name, { shiftKey: true })), name).toBe("later");
    }
    expect(arranging(key("Delete"))).toBe("remove");
    expect(arranging(key("Backspace"))).toBe("remove");
    expect(arranging(key("Delete", { repeat: true })), "held").toBeNull();
    // the bare keys and the chords of the browser and the system are theirs
    expect(arranging(key("ArrowUp"))).toBeNull();
    expect(
      arranging(key("ArrowLeft", { shiftKey: true, altKey: true })),
    ).toBeNull();
    expect(
      arranging(key("ArrowUp", { shiftKey: true, ctrlKey: true })),
    ).toBeNull();
    expect(arranging(key("Delete", { shiftKey: true }))).toBeNull();
    expect(
      arranging(key("ArrowUp", { shiftKey: true, isComposing: true })),
    ).toBeNull();
  });
});

describe("the keys of a prompt field", () => {
  const press = (
    name: string,
    more: Partial<KeyLike>,
    state: "closed" | "open" | "chosen",
    mac = false,
  ) => completing(key(name, more), state, mac);

  it("go into the list from nothing chosen, Tab takes the first, Enter and ↑ stay the field's", () => {
    expect(press("ArrowDown", {}, "open")).toBe("next");
    expect(press("ArrowDown", { ctrlKey: true }, "open")).toBe("next");
    expect(press("j", { ctrlKey: true }, "open")).toBe("next");
    expect(press("Tab", {}, "open")).toBe("choose");
    // a line break, and the caret up a line: the list closes and the key does its own
    expect(press("Enter", {}, "open")).toBe("pass");
    expect(press("ArrowUp", {}, "open")).toBe("pass");
    // nothing above nothing chosen, and no going round
    expect(press("ArrowUp", { ctrlKey: true }, "open")).toBe("previous");
    expect(press("k", { ctrlKey: true }, "open")).toBe("previous");
    expect(press("Escape", {}, "open")).toBe("close");
  });

  it("move, choose and close while one is chosen", () => {
    expect(press("ArrowDown", {}, "chosen")).toBe("next");
    expect(press("ArrowUp", {}, "chosen")).toBe("previous");
    expect(press("ArrowUp", { ctrlKey: true }, "chosen")).toBe("previous");
    expect(press("k", { ctrlKey: true }, "chosen")).toBe("previous");
    expect(press("j", { ctrlKey: true }, "chosen")).toBe("next");
    expect(press("Enter", {}, "chosen")).toBe("choose");
    expect(press("Tab", {}, "chosen")).toBe("choose");
    expect(press("Escape", {}, "chosen")).toBe("close");
    // the Control of macOS moves as Ctrl does
    expect(press("j", { ctrlKey: true }, "chosen", true)).toBe("next");
  });

  it("let the caret move, a draw and the typing go on, closing the list for what is not typing", () => {
    for (const state of ["open", "chosen"] as const) {
      for (const name of ["ArrowLeft", "ArrowRight", "Home", "End"]) {
        expect(press(name, {}, state), name).toBe("pass");
      }
      expect(press("Enter", { ctrlKey: true }, state)).toBe("pass");
      expect(press("Enter", { metaKey: true }, state)).toBe("pass");
      expect(press("j", {}, state)).toBeNull();
      expect(press("Tab", { shiftKey: true }, state)).toBeNull();
    }
  });

  it("leave every key to an IME that composes", () => {
    for (const name of ["Enter", "Tab", "ArrowDown", "Escape"]) {
      expect(press(name, { isComposing: true }, "chosen"), name).toBeNull();
    }
  });

  it("move by Ctrl+J and Ctrl+K under a Caps Lock too, and leave them with Shift alone", () => {
    for (const state of ["open", "chosen"] as const) {
      expect(press("J", { ctrlKey: true }, state), state).toBe("next");
      expect(press("K", { ctrlKey: true }, state), state).toBe("previous");
      for (const name of ["j", "J", "k", "K"]) {
        expect(
          press(name, { ctrlKey: true, shiftKey: true }, state),
          `Shift+${name} ${state}`,
        ).toBeNull();
      }
    }
  });

  it("weigh the item at the caret while no list is open, by keys of each system", () => {
    expect(press("ArrowUp", { ctrlKey: true }, "closed")).toBe("heavier");
    expect(press("ArrowDown", { ctrlKey: true }, "closed")).toBe("lighter");
    expect(
      press("ArrowUp", { altKey: true, metaKey: true }, "closed", true),
    ).toBe("heavier");
    expect(
      press("ArrowDown", { altKey: true, metaKey: true }, "closed", true),
    ).toBe("lighter");
    // the Control+arrows of macOS are the system's
    expect(press("ArrowUp", { ctrlKey: true }, "closed", true)).toBeNull();
    expect(press("ArrowUp", {}, "closed")).toBeNull();
    expect(press("Enter", {}, "closed")).toBeNull();
    expect(
      press("ArrowUp", { ctrlKey: true, repeat: true }, "closed"),
      "held",
    ).toBe("heavier");
  });
});

describe("what opens the list", () => {
  it("is typing and deleting, an IME's too, not pasting, undoing or a line break", () => {
    for (const kind of [
      "insertText",
      "insertCompositionText",
      "deleteContentBackward",
      "deleteContentForward",
      "deleteWordBackward",
    ]) {
      expect(typing(kind), kind).toBe(true);
    }
    for (const kind of [
      "insertFromPaste",
      "insertFromDrop",
      "historyUndo",
      "historyRedo",
      "insertLineBreak",
      "deleteByCut",
      "",
    ]) {
      expect(typing(kind), kind).toBe(false);
    }
  });
});

describe("the keys of the history", () => {
  it("open it by Ctrl+R wherever the keys are, and keep a set by Ctrl+S from a field", () => {
    for (const where of ["list", "viewer", "field"] as const) {
      expect(action(key("r", { ctrlKey: true }), where), where).toBe("history");
    }
    // the browser's save is never the page's: a set is kept from wherever the keys are
    for (const where of ["list", "viewer", "field"] as const) {
      expect(action(key("s", { ctrlKey: true }), where), where).toBe("save");
    }
    expect(action(key("r"), "list")).toBeNull();
    expect(
      action(key("r", { ctrlKey: true, shiftKey: true }), "list"),
    ).toBeNull();
    // a Caps Lock names the letter in capitals: the browser's reload and save stay stopped
    expect(action(key("R", { ctrlKey: true }), "field")).toBe("history");
    expect(action(key("S", { ctrlKey: true }), "field")).toBe("save");
    expect(
      action(key("R", { ctrlKey: true, shiftKey: true }), "list"),
    ).toBeNull();
  });

  it("move, bring an entry back alone or with its model and size, and let it go", () => {
    const press = (name: string, more: Partial<KeyLike> = {}, mac = false) =>
      recalling(key(name, more), mac);
    expect(press("ArrowDown")).toBe("next");
    expect(press("j", { ctrlKey: true })).toBe("next");
    expect(press("ArrowUp")).toBe("previous");
    expect(press("k", { ctrlKey: true })).toBe("previous");
    expect(press("Enter")).toBe("restore");
    expect(press("Enter", { shiftKey: true })).toBe("whole");
    expect(press("d", { ctrlKey: true })).toBe("remove");
    // the Control+D of macOS deletes forward in a field: Command lets an entry go there
    expect(press("d", { ctrlKey: true }, true)).toBeNull();
    expect(press("d", { metaKey: true }, true)).toBe("remove");
    expect(press("j")).toBeNull();
    expect(press("Enter", { isComposing: true })).toBeNull();
    // under a Caps Lock too, and never with Shift
    expect(press("J", { ctrlKey: true })).toBe("next");
    expect(press("K", { ctrlKey: true })).toBe("previous");
    expect(press("D", { ctrlKey: true })).toBe("remove");
    expect(press("D", { metaKey: true }, true)).toBe("remove");
    for (const name of ["j", "J", "k", "K"]) {
      expect(press(name, { ctrlKey: true, shiftKey: true }), name).toBeNull();
    }
  });
});

describe("the key kept from the browser", () => {
  it("is Ctrl+K, whose search bar the browser never opens, under a Caps Lock too", () => {
    expect(suppresses(key("k", { ctrlKey: true }))).toBe(true);
    expect(suppresses(key("K", { ctrlKey: true }))).toBe(true);
    expect(suppresses(key("k", { ctrlKey: true, repeat: true }))).toBe(true);
  });

  it("is not what an IME composes, K with another modifier, or K alone", () => {
    expect(suppresses(key("k", { ctrlKey: true, isComposing: true }))).toBe(
      false,
    );
    for (const more of ["metaKey", "altKey", "shiftKey"] as const) {
      expect(suppresses(key("k", { ctrlKey: true, [more]: true })), more).toBe(
        false,
      );
      expect(suppresses(key("K", { ctrlKey: true, [more]: true })), more).toBe(
        false,
      );
    }
    expect(suppresses(key("k"))).toBe(false);
    expect(suppresses(key("K", { shiftKey: true }))).toBe(false);
    expect(suppresses(key("j", { ctrlKey: true }))).toBe(false);
  });
});
