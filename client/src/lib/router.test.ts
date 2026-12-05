import { describe, expect, it } from "vitest";

import {
  characterFilterOf,
  go,
  openModels3dForCharacter,
  PATHS,
  router,
  screenOf,
  setModels3dCharacterFilter,
} from "./router.svelte";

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

  it("parses and preserves character_id filter for the 3D models screen", () => {
    expect(characterFilterOf("?character_id=12")).toBe(12);
    expect(characterFilterOf("?character_id=0")).toBeNull();
    expect(characterFilterOf("?character_id=abc")).toBeNull();
    expect(characterFilterOf("")).toBeNull();

    openModels3dForCharacter(7);
    expect(router.screen).toBe("models3d");
    expect(router.models3dCharacterId).toBe(7);
    expect(window.location.pathname).toBe("/models-3d");
    expect(window.location.search).toBe("?character_id=7");

    setModels3dCharacterFilter(null);
    expect(router.models3dCharacterId).toBeNull();
    expect(window.location.search).toBe("");

    go("gacha");
    expect(router.screen).toBe("gacha");
  });
});
