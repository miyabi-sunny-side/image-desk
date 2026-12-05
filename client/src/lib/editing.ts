// Writing into a prompt field as typing would, so that the browser's undo takes it back: the
// one way the page writes into a field, and whether it is writing now.

import type { Edit } from "./prompting";

let writing = false;

/** Whether the page is writing into a field now: what it writes is no typing. */
export function pageWriting(): boolean {
  return writing;
}

/** Makes `edit` in `field` as typing would, leaving the caret where `edit` says. */
export function write(field: HTMLTextAreaElement, edit: Edit): void {
  writing = true;
  try {
    field.focus({ preventScroll: true });
    field.setSelectionRange(edit.from, edit.to);
    // a field that is folded away takes no keys: what is typed would go elsewhere
    const typed =
      document.activeElement === field &&
      typeof document.execCommand === "function" &&
      document.execCommand("insertText", false, edit.insert);
    if (!typed) {
      field.setRangeText(edit.insert, edit.from, edit.to, "end");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    }
    field.setSelectionRange(edit.caret, edit.caret);
  } finally {
    writing = false;
  }
}
