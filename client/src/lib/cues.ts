// The cues of a box that scrolls within the page: at its top while more of what it holds lies
// above what is seen of it, at its bottom while more lies below, and none while all is seen
// (DESIGN.md, 内容と補助情報).

/** Whether more lies above and below what is seen of a box scrolled `top` pixels, `seen`
 * pixels high, of `whole` pixels: a pixel is left to a page zoomed. */
export function cues(box: { top: number; seen: number; whole: number }): {
  above: boolean;
  below: boolean;
} {
  return {
    above: box.top >= 1,
    below: box.top + box.seen <= box.whole - 1,
  };
}

/** Marks `node`, a box that scrolls, `data-more-above` and `data-more-below` as `cues` tell,
 * again as it scrolls and as it or what it holds changes size. */
export function scrollCues(node: HTMLElement): { destroy: () => void } {
  const mark = () => {
    const more = cues({
      top: node.scrollTop,
      seen: node.clientHeight,
      whole: node.scrollHeight,
    });
    node.toggleAttribute("data-more-above", more.above);
    node.toggleAttribute("data-more-below", more.below);
  };
  const sizes =
    typeof ResizeObserver === "undefined" ? null : new ResizeObserver(mark);
  const watch = () => {
    sizes?.disconnect();
    sizes?.observe(node);
    for (const child of node.children) {
      sizes?.observe(child);
    }
    mark();
  };
  const changes = new MutationObserver(watch);
  changes.observe(node, { childList: true });
  node.addEventListener("scroll", mark, { passive: true });
  watch();
  return {
    destroy() {
      changes.disconnect();
      sizes?.disconnect();
      node.removeEventListener("scroll", mark);
    },
  };
}
