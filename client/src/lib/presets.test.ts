import { describe, expect, it } from "vitest";

import {
  appendPreset,
  characterPrompt,
  hasPreset,
  matchesQuery,
  removePreset,
  togglePreset,
} from "./presets";

function apply(text: string, edit: ReturnType<typeof appendPreset>): string {
  if (edit === null) {
    return text;
  }
  return text.slice(0, edit.from) + edit.insert + text.slice(edit.to);
}

describe("presets helpers", () => {
  it("detects whether all items of a preset are already present", () => {
    expect(
      hasPreset(
        "1girl, upper body, looking at viewer",
        "upper body, looking at viewer",
      ),
    ).toBe(true);
    expect(
      hasPreset("1girl, upper_body", "upper body, looking at viewer"),
    ).toBe(false);
    expect(hasPreset("1girl", "")).toBe(false);
  });

  it("appends preset items without duplicate commas or duplicate items", () => {
    expect(apply("", appendPreset("", "upper body, looking at viewer"))).toBe(
      "upper body, looking at viewer",
    );
    expect(
      apply("1girl", appendPreset("1girl", "upper body, looking at viewer")),
    ).toBe("1girl, upper body, looking at viewer");
    expect(apply("1girl, ", appendPreset("1girl, ", "sitting"))).toBe(
      "1girl, sitting",
    );
    expect(
      apply(
        "1girl, upper body",
        appendPreset("1girl, upper body", "upper body, looking at viewer"),
      ),
    ).toBe("1girl, upper body, looking at viewer");
    expect(
      appendPreset(
        "1girl, upper body, looking at viewer",
        "upper body, looking at viewer",
      ),
    ).toBeNull();
  });

  it("removes all items of a preset in a single edit", () => {
    expect(
      apply(
        "1girl, upper body, looking at viewer, smile",
        removePreset(
          "1girl, upper body, looking at viewer, smile",
          "upper body, looking at viewer",
        ),
      ),
    ).toBe("1girl, smile");
    expect(apply("sitting", removePreset("sitting", "sitting"))).toBe("");
  });

  it("toggles a preset on and off", () => {
    const added = apply("1girl", togglePreset("1girl", "peace sign, smile"));
    expect(added).toBe("1girl, peace sign, smile");
    const removed = apply(added, togglePreset(added, "peace sign, smile"));
    expect(removed).toBe("1girl");
  });

  it("matches and removes presets containing LoRAs even after LoRA strength changes", () => {
    const body = "<lora:hero_char:0.8>, 1girl, red hair";
    const inserted = apply("", togglePreset("", body));
    expect(inserted).toBe(body);

    // After user adjusts LoRA strength (or changes case / omits strength)
    const adjusted = "<lora:HERO_CHAR:0.6>, 1girl, red hair";
    expect(hasPreset(adjusted, body)).toBe(true);
    expect(hasPreset("<lora:hero_char>, 1girl, red hair", body)).toBe(true);
    expect(appendPreset(adjusted, body)).toBeNull();

    // Missing tags are appended without duplicating the LoRA
    expect(
      apply(
        "sky, <lora:hero_char:0.6>",
        appendPreset("sky, <lora:hero_char:0.6>", body),
      ),
    ).toBe("sky, <lora:hero_char:0.6>, 1girl, red hair");

    // Removing the preset removes the strength-changed LoRA as well
    expect(apply(adjusted, togglePreset(adjusted, body))).toBe("");
    expect(
      apply(
        `sky, ${adjusted}, smile`,
        togglePreset(`sky, ${adjusted}, smile`, body),
      ),
    ).toBe("sky, smile");
  });

  it("selects character text according to model family with fallback", () => {
    const char = {
      tags: "1girl, red hair",
      description: "A young woman with red hair",
    };
    expect(characterPrompt(char, "sdxl")).toBe("1girl, red hair");
    expect(characterPrompt(char, "anima")).toBe("1girl, red hair");
    expect(characterPrompt(char, "moss-image")).toBe("1girl, red hair");
    expect(characterPrompt(char, null)).toBe("1girl, red hair");
    expect(characterPrompt(char, "krea2")).toBe("A young woman with red hair");
    expect(characterPrompt(char, "minimax-h3-image")).toBe(
      "A young woman with red hair",
    );
    expect(characterPrompt(char, "qwen-image-2.1")).toBe(
      "A young woman with red hair",
    );
    expect(
      characterPrompt({ tags: "", description: "desc only" }, "sdxl"),
    ).toBe("desc only");
    expect(
      characterPrompt({ tags: "tags only", description: "" }, "krea2"),
    ).toBe("tags only");
  });

  it("matches search queries across label, reading, and body", () => {
    expect(
      matchesQuery("", ["バストアップ", "ばすとあっぷ", "upper body"]),
    ).toBe(true);
    expect(
      matchesQuery("ばすと", ["バストアップ", "ばすとあっぷ", "upper body"]),
    ).toBe(true);
    expect(
      matchesQuery("UPPER", ["バストアップ", "ばすとあっぷ", "upper body"]),
    ).toBe(true);
    expect(
      matchesQuery("バスト upper", [
        "バストアップ",
        "ばすとあっぷ",
        "upper body",
      ]),
    ).toBe(true);
    expect(
      matchesQuery("sitting", ["バストアップ", "ばすとあっぷ", "upper body"]),
    ).toBe(false);
  });
});
