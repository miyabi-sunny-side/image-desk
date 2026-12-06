// What the Vitest DOM tests do with the frame of the page: go to a screen by the rail, and show
// the pictures of a tab of the desk.
import { fireEvent, screen, within } from "@testing-library/svelte";

/** The rail of the screens. */
export function rail(): HTMLElement {
  return screen.getByRole("navigation", { name: "画面" });
}

/** Goes to the screen named `name` by its link in the rail. */
export async function toScreen(name: string): Promise<void> {
  await fireEvent.click(within(rail()).getByRole("link", { name }));
}

/** Shows the pictures of the tab named `name` beside the form of the desk. */
export async function showTab(
  name: "候補フィード" | "最近の棚",
): Promise<void> {
  await fireEvent.click(screen.getByRole("tab", { name }));
}
