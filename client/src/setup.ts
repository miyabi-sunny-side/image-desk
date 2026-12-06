// What every Vitest DOM test begins with: the frame of the page as it is the first time it opens.
import { beforeEach } from "vitest";

import { panels } from "./lib/panels.svelte";
import { thumbs } from "./lib/thumbs.svelte";

beforeEach(() => {
  panels.side = true;
  panels.tags = false;
  panels.views = { gacha: "feed", edit: "shelf" };
  thumbs.size = "m";
});
