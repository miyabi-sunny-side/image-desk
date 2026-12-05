// Whether the window is wide: the rail of the screens down its left, the form beside the
// pictures. A narrow one has the screens behind a button, and one column.

/** The least width of a wide window, in pixels: the breakpoint the styles use too. */
export const WIDE = 1024;

const query = window.matchMedia?.(`(min-width: ${WIDE}px)`);
let wide = $state(query?.matches ?? true);
query?.addEventListener("change", (event) => (wide = event.matches));

export const viewport = {
  get wide(): boolean {
    return wide;
  },
};
