// Moving an element out to the end of the body while it is there: out of a dialog, whose
// transform would hold a fixed element to the dialog and whose scrolling would cut it off.

export function portal(node: HTMLElement): { destroy: () => void } {
  document.body.append(node);
  return {
    destroy() {
      node.remove();
    },
  };
}
