// The screens as the page leads to them: in the order and the groups the rail and the menu
// show, each with its icon and the short word under it.
import type { Screen } from "./router.svelte";

export interface Place {
  screen: Screen;
  /** The word under its icon in the rail: its name, or the short of it. */
  short: string;
  icon: string;
}

/** The screens by what they are for: making pictures, looking at them, and what they are made
 * with. */
export const PLACES: readonly (readonly Place[])[] = [
  [
    { screen: "gacha", short: "ガチャ", icon: "sparkles" },
    { screen: "edit", short: "加工", icon: "wand-sparkles" },
    { screen: "templates", short: "流れ", icon: "workflow" },
  ],
  [
    { screen: "shelf", short: "棚", icon: "layout-grid" },
    { screen: "album", short: "アルバム", icon: "star" },
    { screen: "inbox", short: "受信箱", icon: "inbox" },
  ],
  [
    { screen: "characters", short: "キャラ", icon: "user-round" },
    { screen: "poses", short: "ポーズ", icon: "person-standing" },
    { screen: "models3d", short: "3D", icon: "layers" },
    { screen: "loras", short: "LoRA", icon: "layers" },
    { screen: "sets", short: "セット", icon: "bookmark" },
  ],
];

/** The settings, at the foot of the rail. */
export const SETTINGS: Place = {
  screen: "settings",
  short: "設定",
  icon: "settings",
};
