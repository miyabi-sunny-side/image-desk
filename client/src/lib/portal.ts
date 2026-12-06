// Moving an element out to the end of the body while it is there: out of a sticky panel or
// dialog, whose stacking context, transform, or scrolling would trap or cut off a fixed element.

export function portal(node: HTMLElement): { destroy: () => void } {
  const active = document.activeElement;
  const hadFocus = active instanceof HTMLElement && node.contains(active);
  document.body.append(node);
  if (hadFocus && document.activeElement !== active) {
    active.focus({ preventScroll: true });
  }
  return {
    destroy() {
      node.remove();
    },
  };
}
