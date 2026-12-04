// What the jsdom tests do to the viewer of a finished picture: hand it on by one of the
// choices of its button.
import { fireEvent, within } from "@testing-library/svelte";

/** Opens the choices of the viewer `viewer` and presses the one named `label`, the keys on
 * the button of the choices, as a press from the keys leaves them. */
export async function handOn(
  viewer: HTMLElement,
  label: string,
): Promise<void> {
  const button = within(viewer).getByRole("button", { name: "渡す" });
  button.focus();
  await fireEvent.click(button);
  const choice = within(viewer).getByRole("button", { name: label });
  choice.focus();
  await fireEvent.click(choice);
}
