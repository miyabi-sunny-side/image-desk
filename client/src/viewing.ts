// What the Vitest DOM tests do with a finished picture: use it by one of the choices of 使う.
import { fireEvent, within } from "@testing-library/svelte";

/** Opens the choices of the viewer `viewer` and presses the one named `label`, the keys on
 * the button of the choices, as a press from the keys leaves them. */
export async function handOn(
  viewer: HTMLElement,
  label: string,
): Promise<void> {
  const button = within(viewer).getByRole("button", { name: "使う" });
  button.focus();
  await fireEvent.click(button);
  const choice = within(viewer).getByRole("button", { name: label });
  choice.focus();
  await fireEvent.click(choice);
}
