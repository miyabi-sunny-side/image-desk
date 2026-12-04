// Where a caret of a field is in the window: measured on a copy of the field (a mirror) that
// lays its text out as the field does, with its scrolling taken off.

/** What of the style of a field lays its text out. */
const COPIED = [
  "fontFamily",
  "fontSize",
  "fontStyle",
  "fontVariant",
  "fontWeight",
  "fontStretch",
  "letterSpacing",
  "wordSpacing",
  "lineHeight",
  "textTransform",
  "textIndent",
  "tabSize",
  "paddingTop",
  "paddingRight",
  "paddingBottom",
  "paddingLeft",
] as const;

/** Where the place `index` of the text of `field` is in the window: its left, its top, the
 * height of its line, and where the lines of the field begin. */
export function caretPoint(
  field: HTMLTextAreaElement,
  index: number,
): { x: number; y: number; line: number; start: number } {
  const style = getComputedStyle(field);
  const mirror = document.createElement("div");
  for (const property of COPIED) {
    mirror.style[property] = style[property];
  }
  Object.assign(mirror.style, {
    position: "absolute",
    top: "0",
    left: "0",
    visibility: "hidden",
    boxSizing: "content-box",
    border: "0",
    whiteSpace: "pre-wrap",
    overflowWrap: "break-word",
    wordBreak: style.wordBreak,
    // the width the text is laid out in: within the padding, without a scroll bar
    width: `${field.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)}px`,
  });
  mirror.textContent = field.value.slice(0, index);
  const marker = document.createElement("span");
  // what follows lays the line out as the field does, so that it wraps at the same place
  marker.textContent = field.value.slice(index) || ".";
  mirror.append(marker);
  document.body.append(mirror);
  const box = field.getBoundingClientRect();
  const line = parseFloat(style.lineHeight) || marker.offsetHeight;
  const point = {
    x: box.left + field.clientLeft + marker.offsetLeft - field.scrollLeft,
    y: box.top + field.clientTop + marker.offsetTop - field.scrollTop,
    line,
    start:
      box.left +
      field.clientLeft +
      parseFloat(style.paddingLeft) -
      field.scrollLeft,
  };
  mirror.remove();
  return point;
}
