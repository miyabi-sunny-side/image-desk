import { describe, expect, it } from "vitest";

import { PATHS, screenOf } from "./router.svelte";

describe("the screens of the page", () => {
  it("tells the screen of a path, the gachas for any other", () => {
    expect(screenOf("/")).toBe("gacha");
    expect(screenOf("/settings")).toBe("settings");
    expect(screenOf("/settings/")).toBe("settings");
    expect(screenOf("/nowhere")).toBe("gacha");
    expect(screenOf("/settingsx")).toBe("gacha");
  });

  it("has a path for each screen that leads back to it", () => {
    for (const [screen, path] of Object.entries(PATHS)) {
      expect(screenOf(path)).toBe(screen);
    }
  });
});
