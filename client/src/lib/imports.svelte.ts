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

/** Why the desk refused a picture, `told` as it says it: in short Japanese where it is known,
 * else as it came. */
export function refused(told: string): string {
  const broken = /^the (PNG|JPEG|WebP) is broken/.exec(told);
  if (broken !== null) {
    return `${broken[1]}が壊れています`;
  }
  if (told.startsWith("the picture is no PNG it can read")) {
    return "PNGが読めません";
  }
  if (told === "the picture is no PNG, JPEG or WebP") {
    return "PNG・JPEG・WebPではありません";
  }
  const sides =
    /^the picture is (\d+)x(\d+): its sides are (\d+) pixels at most/.exec(
      told,
    );
  if (sides !== null) {
    return `大きすぎます（${sides[1]}×${sides[2]}。1辺は${sides[3]}pxまで）`;
  }
  const pixels = /^the picture is (\d+)x(\d+): it is (\d+) pixels at most/.exec(
    told,
  );
  if (pixels !== null) {
    const most = Number(pixels[3]);
    const much = most % 10_000 === 0 ? `${most / 10_000}万` : String(most);
    return `大きすぎます（${pixels[1]}×${pixels[2]}。${much}画素まで）`;
  }
  if (told === "the picture is too large") {
    return "大きすぎます";
  }
  return told;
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
        this.failures = [...this.failures, `${file.name}: ${refused(told)}`];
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
