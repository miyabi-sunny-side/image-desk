// What the menus of what is done with pictures list: the one that opens from a button
// (ActionMenu.svelte) and the one that opens on a picture (ContextMenu.svelte).

/** A choice: what it is called, the attribute it is found by, what it does, and why it
 * cannot be done, when it cannot. */
export interface Choice {
  label: string;
  mark: string;
  run: () => void;
  why?: string | null;
  /** Whether it begins a group of its own, set apart from those before it. */
  apart?: boolean;
  /** Whether it stops or takes away what does not come back: told in the colour of danger. */
  danger?: boolean;
  /** The key that does the same where the menu opened, told beside its name. */
  key?: string;
}

/** The choice the keys go to for `key` from the one at `at` of `count`: the next and the one
 * before by the arrows and by j and k, stopping at the ends; the first and the last by Home
 * and End. Null for a key that moves nothing. */
export function stepped(key: string, at: number, count: number): number | null {
  if (key === "ArrowDown" || key === "j") {
    return Math.min(at + 1, count - 1);
  }
  if (key === "ArrowUp" || key === "k") {
    return Math.max(at - 1, 0);
  }
  if (key === "Home") {
    return 0;
  }
  return key === "End" ? count - 1 : null;
}
