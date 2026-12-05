// How large the pictures of the lists are shown: chosen once for all of them, and kept in the
// browser.

export type ThumbSize = "s" | "m" | "l";

export const THUMB_SIZES: readonly ThumbSize[] = ["s", "m", "l"];
export const THUMBS_STORAGE_KEY = "image-desk:thumbs";

function kept(): ThumbSize {
  try {
    const stored = window.localStorage.getItem(THUMBS_STORAGE_KEY);
    return THUMB_SIZES.find((size) => size === stored) ?? "m";
  } catch {
    // Storage can be unavailable (private mode).
    return "m";
  }
}

class Thumbs {
  size = $state<ThumbSize>(kept());

  choose(size: ThumbSize): void {
    this.size = size;
    try {
      window.localStorage.setItem(THUMBS_STORAGE_KEY, size);
    } catch {
      // Keeping it is best-effort.
    }
  }
}

export const thumbs = new Thumbs();
