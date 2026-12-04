// Pictures brought onto the shelf: chosen as files, dropped or pasted. Each is looked at before
// it is sent, and what is refused is told with why.
import { importPicture } from "./api";
import { feed } from "./feed.svelte";

/** The kinds of picture the shelf takes. */
const KINDS = new Set(["image/png", "image/jpeg", "image/webp"]);
/** The most a picture brought may weigh, in bytes. */
export const LARGEST = 64 * 1024 * 1024;

/** Why `file` cannot be brought, if it cannot: told before anything is sent. */
export function refusal(file: {
  name: string;
  type: string;
  size: number;
}): string | null {
  if (!KINDS.has(file.type)) {
    return `${file.name}: PNG・JPEG・WebPではありません`;
  }
  if (file.size > LARGEST) {
    return `${file.name}: 大きすぎます（64MBまで）`;
  }
  return null;
}

class Imports {
  /** How many are being sent. */
  sending = $state(0);
  /** Why what was brought last was refused, one line each. */
  failures = $state<string[]>([]);

  /** Brings `files` onto the shelf, one after another. */
  async bring(files: Iterable<File>): Promise<void> {
    const all = [...files];
    if (all.length === 0) {
      return;
    }
    this.failures = [];
    let kept = 0;
    for (const file of all) {
      const why = refusal(file);
      if (why !== null) {
        this.failures = [...this.failures, why];
        continue;
      }
      this.sending += 1;
      try {
        await importPicture(file, file.name || "pasted.png");
        kept += 1;
      } catch (error) {
        const told = error instanceof Error ? error.message : String(error);
        this.failures = [...this.failures, `${file.name}: ${told}`];
      } finally {
        this.sending -= 1;
      }
    }
    if (kept > 0) {
      await feed.refresh();
    }
  }
}

/** The pictures brought by the page. */
export const imports = new Imports();
