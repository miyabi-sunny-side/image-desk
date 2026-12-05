import { describe, expect, it } from "vitest";

import {
  added,
  confirmed,
  insertTriggers,
  kept,
  items,
  loraOf,
  loraTriggers,
  lorasIn,
  parseLoras,
  quoteItem,
  removedLora,
  setLoraStrength,
  names,
  removed,
  tagOf,
  upsertLora,
  fragment,
  placed,
  pieces,
  reweighed,
  type Edit,
} from "./prompting";

/** `text` with the caret where `|` is. */
function at(written: string): [string, number] {
  return [written.replace("|", ""), written.indexOf("|")];
}

/** What `edit` makes of `text`, with the caret shown as `|`. */
function applied(text: string, edit: Edit | null): string {
  if (edit === null) {
    return "(nothing)";
  }
  const made = text.slice(0, edit.from) + edit.insert + text.slice(edit.to);
  return made.slice(0, edit.caret) + "|" + made.slice(edit.caret);
}

describe("the item typed", () => {
  it("is what is written after the last comma or line break before the caret", () => {
    expect(fragment(...at("aka|"))).toEqual({ start: 0, end: 3, query: "aka" });
    expect(fragment(...at("red hair, ega|"))).toEqual({
      start: 10,
      end: 13,
      query: "ega",
    });
    expect(fragment(...at("sky\nうみ|"))).toEqual({
      start: 4,
      end: 6,
      query: "うみ",
    });
    expect(fragment(...at("red hair, blue sk|y"))).toEqual({
      start: 10,
      end: 18,
      query: "blue sk",
    });
  });

  it("leaves out the spaces and brackets it begins with, and nothing typed is no item", () => {
    expect(fragment(...at("a, (red ha|"))?.query).toBe("red ha");
    expect(fragment(...at("a, ((smi|"))?.query).toBe("smi");
    expect(fragment(...at("a, |"))).toBeNull();
    expect(fragment(...at("|"))).toBeNull();
    expect(fragment(...at("a,   |"))).toBeNull();
  });

  it("does not take an escaped comma for a separator", () => {
    expect(fragment(...at("tag a\\, b|"))?.query).toBe("tag a\\, b");
    expect(fragment(...at("x\\\\, sm|"))?.query, "an escaped backslash").toBe(
      "sm",
    );
  });

  it("stops before a weight or a bracket that follows the caret", () => {
    expect(fragment(...at("(red ha|ir:1.2)"))).toEqual({
      start: 1,
      end: 9,
      query: "red ha",
    });
  });
});

describe("a candidate confirmed", () => {
  it("takes the place of what was typed, with a separator to go on from", () => {
    const [text, caret] = at("aka|");
    expect(
      applied(text, confirmed(text, fragment(text, caret)!, "red hair")),
    ).toBe("red hair, |");
  });

  it("does not write a second separator where one follows", () => {
    const [text, caret] = at("ega|, sky");
    expect(
      applied(text, confirmed(text, fragment(text, caret)!, "smile")),
    ).toBe("smile, |sky");
    const [tight, place] = at("ega|,sky");
    expect(
      applied(tight, confirmed(tight, fragment(tight, place)!, "smile")),
    ).toBe("smile, |sky");
  });

  it("writes the separator before a line break, and keeps the rest of the item that follows", () => {
    const [text, caret] = at("ega|\nsky");
    expect(
      applied(text, confirmed(text, fragment(text, caret)!, "smile")),
    ).toBe("smile, |\nsky");
    const [weighted, place] = at("(red ha|:1.2), sky");
    expect(
      applied(
        weighted,
        confirmed(weighted, fragment(weighted, place)!, "red hair"),
      ),
    ).toBe("(red hair|:1.2), sky");
  });

  it("puts a set's prompt in whole", () => {
    const [text, caret] = at("sky, my se|");
    expect(
      applied(
        text,
        confirmed(text, fragment(text, caret)!, "red hair, (smile:1.2)"),
      ),
    ).toBe("sky, red hair, (smile:1.2), |");
  });
});

describe("the weight of the item at the caret", () => {
  const up = (written: string) => {
    const [text, caret] = at(written);
    return applied(text, reweighed(text, caret, 1));
  };
  const down = (written: string) => {
    const [text, caret] = at(written);
    return applied(text, reweighed(text, caret, -1));
  };

  it("goes up and down by 0.1, written as the server reads it, the caret on its letter", () => {
    expect(up("red |hair")).toBe("(red |hair:1.1)");
    expect(up("sky, red h|air, smile")).toBe("sky, (red h|air:1.1), smile");
    expect(up("(red h|air:1.2)")).toBe("(red h|air:1.3)");
    expect(down("(red h|air:1.2)")).toBe("(red h|air:1.1)");
    expect(down("red h|air")).toBe("(red h|air:0.9)");
  });

  it("takes the brackets off once it is 1 again", () => {
    expect(down("a, (red h|air:1.1), b")).toBe("a, red h|air, b");
    expect(up("(sk|y:0.9)")).toBe("sk|y");
  });

  it("reads (x) and its nesting as 1.1 each, and writes them as a number", () => {
    expect(up("(red h|air)")).toBe("(red h|air:1.2)");
    expect(down("(red h|air)")).toBe("red h|air");
    expect(up("((red h|air))")).toBe("(red h|air:1.3)");
    expect(up("(((sk|y)))")).toBe("(sk|y:1.4)");
  });

  it("weighs the group the caret is in, and keeps brackets that are part of the text", () => {
    expect(up("(red hair, blue e|yes:0.8)")).toBe("(red hair, blue e|yes:0.9)");
    expect(up("akagi (kanc|olle), sky")).toBe("(akagi (kanc|olle):1.1), sky");
  });

  it("goes on from a caret before, after or within the weight of the brackets", () => {
    expect(up("(red hair:1.1)|")).toBe("(red hair:1.2)|");
    expect(down("a, (red hair:1.1)|, b")).toBe("a, red hair|, b");
    expect(up("(red hair, blue eyes:0.8)|")).toBe("(red hair, blue eyes:0.9)|");
    expect(up("((sky:1.2))|")).toBe("(sky:1.4)|");
    expect(up("a, |(red hair:1.1)")).toBe("a, |(red hair:1.2)");
    expect(up("(red hair:1.|1)")).toBe("(red hair|:1.2)");
  });

  it("stays within 0.1 and 3, and does nothing where there is no item", () => {
    expect(down("(sk|y:0.1)")).toBe("(sk|y:0.1)");
    expect(up("(sk|y:3)")).toBe("(sk|y:3)");
    const [text, caret] = at("a, |, b");
    expect(reweighed(text, caret, 1)).toBeNull();
  });
});

describe("the list placed by the caret", () => {
  const window = { width: 375, height: 812 };

  it("opens below the caret, from its left", () => {
    expect(
      placed({ x: 40, y: 200, line: 24 }, { width: 300, height: 200 }, window),
    ).toEqual({ left: 40, top: 228, above: false, height: 200 });
  });

  it("stays within the window at the right edge", () => {
    expect(
      placed({ x: 300, y: 200, line: 24 }, { width: 300, height: 200 }, window)
        .left,
    ).toBe(375 - 8 - 300);
    expect(
      placed({ x: 0, y: 200, line: 24 }, { width: 400, height: 200 }, window)
        .left,
    ).toBe(8);
  });

  it("opens above the caret when below would leave the window and above is roomier", () => {
    expect(
      placed({ x: 40, y: 700, line: 24 }, { width: 300, height: 200 }, window),
    ).toEqual({ left: 40, top: 496, above: true, height: 200 });
  });

  it("is cut to the roomier side when neither holds it whole", () => {
    const low = { width: 1280, height: 420 };
    expect(
      placed({ x: 40, y: 300, line: 24 }, { width: 420, height: 320 }, low),
    ).toEqual({ left: 40, top: 8, above: true, height: 288 });
    expect(
      placed({ x: 40, y: 100, line: 24 }, { width: 420, height: 320 }, low),
    ).toEqual({ left: 40, top: 128, above: false, height: 284 });
  });
});

describe("the text sent, piece by piece", () => {
  it("is cut where the items are, a line break where one follows", () => {
    expect(
      pieces("red hair, (smile:1.2)\nsky", [
        { break: false },
        { break: true },
        { break: false },
      ]),
    ).toEqual(["red hair", "(smile:1.2)", "sky"]);
  });

  it("is not cut when it cannot be told apart item by item", () => {
    expect(pieces("a, b, c", [{ break: false }, { break: false }])).toBeNull();
    expect(pieces("", [])).toEqual([]);
  });
});

describe("the items of a prompt and the tags they name", () => {
  it("are what lies between the separators, trimmed, blank ones left out", () => {
    expect(items("red hair, (smile:1.2),\\, ,\nsky\\, blue")).toEqual([
      { start: 0, end: 8, text: "red hair" },
      { start: 10, end: 21, text: "(smile:1.2)" },
      { start: 22, end: 24, text: "\\," },
      { start: 27, end: 37, text: "sky\\, blue" },
    ]);
    expect(items("")).toEqual([]);
  });

  it("name a tag without their weights, escapes or case", () => {
    expect(tagOf("Red Hair")).toBe("red_hair");
    expect(tagOf("(red hair:1.2)")).toBe("red_hair");
    expect(tagOf("((smile))")).toBe("smile");
    expect(tagOf("akagi \\(kancolle\\)")).toBe("akagi_(kancolle)");
    expect(tagOf("akagi (kancolle)")).toBe("akagi_(kancolle)");
    expect(names("red hair, (smile:1.1)\nsky")).toEqual(
      new Set(["red_hair", "smile", "sky"]),
    );
  });
});

describe("a tag added at the caret", () => {
  const add = (written: string, insert: string) => {
    const [text, caret] = at(written);
    return applied(text, added(text, caret, insert));
  };

  it("goes where an item begins, with a comma to go on from", () => {
    expect(add("|", "red hair")).toBe("red hair, |");
    expect(add("sky, |", "red hair")).toBe("sky, red hair, |");
    expect(add("sky,|", "red hair")).toBe("sky, red hair, |");
    expect(add("sky\n|", "red hair")).toBe("sky\nred hair, |");
    expect(add("sky, |smile", "red hair")).toBe("sky, red hair, |smile");
  });

  it("fills an empty item before a separator without a second one", () => {
    expect(add("sky, |, smile", "red hair")).toBe("sky, red hair|, smile");
    expect(add("sky, |\nsmile", "red hair")).toBe("sky, red hair|\nsmile");
  });

  it("goes after the item the caret is in, not into it", () => {
    expect(add("sky, red h|air, smile", "long hair")).toBe(
      "sky, red hair, long hair|, smile",
    );
    expect(add("sky|", "red hair")).toBe("sky, red hair, |");
    expect(add("sky  |\nsmile", "red hair")).toBe("sky, red hair|  \nsmile");
  });

  it("goes on in order, one after another", () => {
    const [text, caret] = at("sky, |, smile");
    const first = added(text, caret, "red hair");
    const once = applied(text, first).replace("|", "");
    const second = added(once, first.caret, "long hair");
    expect(applied(once, second)).toBe("sky, red hair, long hair|, smile");
  });
});

describe("a tag taken out", () => {
  const take = (text: string, name: string) => {
    const edit = removed(text, name);
    return edit === null ? null : applied(text, edit);
  };

  it("goes with the comma after it, else the one before it", () => {
    expect(take("red hair, smile", "red_hair")).toBe("|smile");
    expect(take("red hair, smile", "smile")).toBe("red hair|");
    expect(take("red hair, smile, ", "smile")).toBe("red hair, |");
    expect(take("a, (red hair:1.2), b", "red_hair")).toBe("a, |b");
  });

  it("takes the line it was alone on with it, leaving no empty line", () => {
    expect(take("a\nred hair\nb", "red_hair")).toBe("a\n|b");
    expect(take("a\nred hair", "red_hair")).toBe("a|");
    expect(take("red hair\nb", "red_hair")).toBe("|b");
    expect(take("a\nred hair, \nb", "red_hair")).toBe("a\n|b");
    // not alone: the line stays
    expect(take("a\nred hair, sky\nb", "red_hair")).toBe("a\n|sky\nb");
  });

  it("is nothing where the tag is not", () => {
    expect(take("red hair, smile", "sky")).toBeNull();
  });
});

describe("the LoRAs of a prompt", () => {
  it("are read from their items, with the strength written or none", () => {
    expect(loraOf("<lora:sea_view:0.8>")).toEqual({
      name: "sea_view",
      strength: 0.8,
    });
    expect(loraOf("<lora:sea_view>")).toEqual({
      name: "sea_view",
      strength: null,
    });
    expect(loraOf("<lora:sea_view:-1.5>")?.strength).toBe(-1.5);
    expect(loraOf("sea view")).toBeNull();
    expect(lorasIn("sky, <lora:sea_view:0.8>\n<lora:soft_light>, sea")).toEqual(
      new Set(["sea_view", "soft_light"]),
    );
  });

  it("go up and down by 0.1 by the keys of the weight, from their own strength when none is written", () => {
    const step = (written: string, steps: number) => {
      const [text, caret] = at(written);
      return applied(
        text,
        reweighed(text, caret, steps, (name) =>
          name === "soft_light" ? 0.6 : 1,
        ),
      );
    };
    expect(step("sky, <lora:sea_v|iew:0.8>, sea", 1)).toBe(
      "sky, <lora:sea_v|iew:0.9>, sea",
    );
    expect(step("<lora:sea_view:0.|8>", -1)).toBe("<lora:sea_view:0.7>|");
    expect(step("<lora:soft_li|ght>", 1)).toBe("<lora:soft_li|ght:0.7>");
    expect(step("<lora:soft_light>|", -1)).toBe("<lora:soft_light:0.5>|");
    // 1 stays written, and the strength stays within -5 and 5
    expect(step("<lora:sea_v|iew:0.9>", 1)).toBe("<lora:sea_v|iew:1>");
    expect(step("<lora:sea_v|iew:5>", 1)).toBe("<lora:sea_v|iew:5>");
    expect(step("<lora:sea_v|iew:-5>", -1)).toBe("<lora:sea_v|iew:-5>");
    expect(step("<lora:sea_v|iew:0.1>", -2)).toBe("<lora:sea_v|iew:-0.1>");
  });

  it("go out with the trained words they were put in with, while those follow as they were", () => {
    const take = (text: string) => {
      const edit = removedLora(text, "sea_view", ["soft light", "calm sea"]);
      return edit === null ? null : applied(text, edit);
    };
    expect(take("sky, <lora:sea_view:0.8>, soft light, calm sea, boat")).toBe(
      "sky, |boat",
    );
    expect(take("sky, <lora:sea_view:0.8>, soft light, calm sea")).toBe("sky|");
    // the words changed or moved: they are the user's now
    expect(take("sky, <lora:sea_view:0.8>, soft light, boat, calm sea")).toBe(
      "sky, |soft light, boat, calm sea",
    );
    expect(take("<lora:sea_view>, (soft light:1.2), calm sea")).toBe(
      "|(soft light:1.2), calm sea",
    );
    expect(take("sky, sea")).toBeNull();
  });

  it("parses LoRAs with spans, case-insensitively and with omitted strength", () => {
    const text =
      "1girl, <LORA:Sea_View:0.8>, <lora:soft_light>, <lora:neg:-1.5>";
    expect(parseLoras(text)).toEqual([
      { name: "Sea_View", strength: 0.8, start: 7, end: 26 },
      { name: "soft_light", strength: null, start: 28, end: 45 },
      { name: "neg", strength: -1.5, start: 47, end: 62 },
    ]);
  });

  it("matches backend prompt::lora_at / walk rules for comma-less, whitespace, and colon-containing forms", () => {
    // Comma-less and adjacent LoRAs
    expect(parseLoras("red hair <lora:a:0.5> smile")).toEqual([
      { name: "a", strength: 0.5, start: 9, end: 21 },
    ]);
    expect(parseLoras("<lora:a><lora:b:-0.5>")).toEqual([
      { name: "a", strength: null, start: 0, end: 8 },
      { name: "b", strength: -0.5, start: 8, end: 21 },
    ]);
    expect(parseLoras("(<lora:a:0.7>:1.3)")).toEqual([
      { name: "a", strength: 0.7, start: 1, end: 13 },
    ]);
    // Last-colon rule: non-numeric suffix stays part of the name
    expect(parseLoras("<lora:re:zero>")).toEqual([
      { name: "re:zero", strength: null, start: 0, end: 14 },
    ]);
    expect(parseLoras("<lora:re:zero:0.8>")).toEqual([
      { name: "re:zero", strength: 0.8, start: 0, end: 18 },
    ]);
    expect(parseLoras("<lora:sea:abc>")).toEqual([
      { name: "sea:abc", strength: null, start: 0, end: 14 },
    ]);
    expect(parseLoras("<lora:sea:1e2>")).toEqual([
      { name: "sea:1e2", strength: null, start: 0, end: 14 },
    ]);
    expect(parseLoras("<lora: sea : 0.8 >")).toEqual([
      { name: "sea", strength: 0.8, start: 0, end: 18 },
    ]);
    // Malformed / whitespace-containing forms are ignored
    for (const bad of [
      "<lora:>",
      "<lora:a b>",
      "<lora:a b:0.8>",
      "<lora:foo:a b>",
      "<lora:a",
      "<lyco:a:1>",
      "a <b> c",
      "<lora::1>",
    ]) {
      expect(parseLoras(bad), bad).toEqual([]);
      expect(loraOf(bad), bad).toBeNull();
    }
    // lorasIn is case-insensitive and handles comma-less LoRAs
    expect(lorasIn("red hair <LORA:Sea_View:0.8> <lora:Soft_Light>")).toEqual(
      new Set(["sea_view", "soft_light"]),
    );
  });

  it("removes comma-less and duplicate LoRAs cleanly", () => {
    const take = (text: string, name: string, words: string[] = []) => {
      const edit = removedLora(text, name, words);
      return edit === null
        ? null
        : text.slice(0, edit.from) + edit.insert + text.slice(edit.to);
    };
    expect(take("red hair <lora:a:0.5> smile", "a")).toBe("red hair smile");
    expect(take("<lora:a:0.5> smile", "a")).toBe("smile");
    expect(take("red hair <lora:a:0.5>", "a")).toBe("red hair");
    expect(take("red hair <lora:a:0.5>, smile", "a")).toBe("red hair, smile");
    expect(take("red hair, <lora:a:0.5> smile", "a")).toBe("red hair, smile");
    expect(take("<lora:a:0.5><lora:b:0.5>", "a")).toBe("<lora:b:0.5>");
    // Duplicate occurrences (case-insensitive) are all removed
    expect(
      take(
        "1girl, <lora:sea_view:0.8>, soft light, <LORA:SEA_VIEW:1.2>, sky",
        "sea_view",
        ["soft light"],
      ),
    ).toBe("1girl, sky");
    expect(take("<lora:sea_view:0.8>, <lora:sea_view:9.0>", "sea_view")).toBe(
      "",
    );
  });

  it("handles escaped compound triggers containing commas and parentheses without duplication", () => {
    const insert = [
      "<lora:my_lora:0.8>",
      quoteItem("1girl, red hair"),
      quoteItem("(glowing eyes)"),
      quoteItem("akagi (kancolle)"),
    ].join(", ");
    expect(insert).toBe(
      "<lora:my_lora:0.8>, 1girl\\, red hair, \\(glowing eyes\\), akagi (kancolle)",
    );
    const triggers = loraTriggers({ insert });
    expect(triggers).toEqual([
      "1girl\\, red hair",
      "\\(glowing eyes\\)",
      "akagi (kancolle)",
    ]);
    const once = upsertLora("", "my_lora", 0.8, triggers);
    expect(once).toBe(insert);
    // Re-inserting triggers does not duplicate any of them
    expect(insertTriggers(once, triggers)).toBe(once);
    // Removing the LoRA takes its escaped triggers out cleanly
    const edit = removedLora(once, "my_lora", triggers);
    expect(edit).not.toBeNull();
    expect(
      once.slice(0, edit!.from) + edit!.insert + once.slice(edit!.to),
    ).toBe("");
  });

  it("sets LoRA strength clamped to [-5.0, 5.0] formatted to 1 decimal place", () => {
    expect(
      setLoraStrength("1girl, <lora:sea_view:0.8>", "sea_view", 1.25),
    ).toBe("1girl, <lora:sea_view:1.3>");
    expect(setLoraStrength("<LORA:Sea_View>", "sea_view", 1)).toBe(
      "<lora:Sea_View:1.0>",
    );
    expect(setLoraStrength("<lora:sea_view:0.8>", "sea_view", 9.9)).toBe(
      "<lora:sea_view:5.0>",
    );
    expect(setLoraStrength("<lora:sea_view:0.8>", "sea_view", -8.2)).toBe(
      "<lora:sea_view:-5.0>",
    );
    expect(setLoraStrength("<lora:sea_view:0.8>", "sea_view", -0)).toBe(
      "<lora:sea_view:0.0>",
    );
    expect(setLoraStrength("1girl", "missing", 0.5)).toBe("1girl");
  });

  it("inserts missing trigger words without duplicates or duplicate commas", () => {
    expect(insertTriggers("1girl, ", ["soft light", "calm sea"])).toBe(
      "1girl, soft light, calm sea",
    );
    expect(
      insertTriggers("1girl, Soft Light", [
        "soft light",
        "calm sea",
        "calm_sea",
      ]),
    ).toBe("1girl, Soft Light, calm sea");
    expect(insertTriggers("1girl, soft light", ["soft light"])).toBe(
      "1girl, soft light",
    );
    expect(insertTriggers("", ["soft light"])).toBe("soft light");
  });

  it("upserts a LoRA and its missing triggers cleanly", () => {
    expect(upsertLora("", "sea_view", 0.8, ["soft light", "calm sea"])).toBe(
      "<lora:sea_view:0.8>, soft light, calm sea",
    );
    expect(
      upsertLora("1girl, soft light, ", "sea_view", 1, [
        "soft light",
        "calm sea",
      ]),
    ).toBe("1girl, soft light, <lora:sea_view:1.0>, calm sea");
    expect(
      upsertLora("1girl, <lora:sea_view:0.8>", "SEA_VIEW", 0.5, ["soft light"]),
    ).toBe("1girl, <lora:sea_view:0.8>");
  });
});

describe("the prompt of a set kept", () => {
  it("leaves the separators and spaces at its ends, but an escaped comma", () => {
    expect(kept("red kettle, red hair, ")).toBe("red kettle, red hair");
    expect(kept("  sky,\n")).toBe("sky");
    expect(kept(", sky")).toBe("sky");
    expect(kept("a\\,")).toBe("a\\,");
    expect(kept(" , \n ")).toBe("");
  });
});
