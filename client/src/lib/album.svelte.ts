// The album as the page changes it: a picture put in or taken out, labels put on a few pictures
// at once (a label named anew is made) or taken off them; and the labels there are, with how
// many pictures bear each. Whether a picture is in the album, and its labels, it tells itself:
// the lists are read again once it changed.
import {
  createLabel,
  fetchLabels,
  putInAlbum,
  putLabel,
  takeLabel,
  takeOutOfAlbum,
  type Final,
  type Label,
} from "./api";
import { feed } from "./feed.svelte";
import { named } from "./labeling";

class Album {
  labels = $state<Label[]>([]);
  /** How many pictures the album holds. */
  count = $state(0);
  /** Why the last change could not be made. */
  failed = $state<string | null>(null);

  /** Reads the labels again, with how many each bears, and how many the album holds. */
  async load(): Promise<void> {
    try {
      const read = await fetchLabels();
      this.labels = read.labels;
      this.count = read.album;
    } catch {
      // read again on the next change
    }
  }

  /** Takes picture `id` out of the album when it is `in` it, else puts it in. */
  async toggle(id: number, inAlbum: boolean): Promise<void> {
    await this.#do(async () => {
      if (inAlbum) {
        await takeOutOfAlbum(id);
      } else {
        await putInAlbum(id);
      }
    });
  }

  /** Puts `ids` in the album. */
  async add(ids: readonly number[]): Promise<void> {
    await this.#do(async () => {
      for (const id of ids) {
        await putInAlbum(id);
      }
    });
  }

  /** Takes `ids` out of the album. */
  async remove(ids: readonly number[]): Promise<void> {
    await this.#do(async () => {
      for (const id of ids) {
        await takeOutOfAlbum(id);
      }
    });
  }

  /** Puts the label named `name` on each of `ids` (and them in the album): a name no label has
   * makes one. Answers the pictures as they are now. */
  async label(ids: readonly number[], name: string): Promise<Final[]> {
    const done: Final[] = [];
    await this.#do(async () => {
      const label = (await this.labelNamed(name)).id;
      for (const id of ids) {
        done.push(await putLabel(id, label));
      }
    });
    return done;
  }

  /** Takes label `label` off each of `ids`. Answers the pictures as they are now. */
  async unlabel(ids: readonly number[], label: number): Promise<Final[]> {
    const done: Final[] = [];
    await this.#do(async () => {
      for (const id of ids) {
        done.push(await takeLabel(id, label));
      }
    });
    return done;
  }

  /** The label named `name`, made when no label has the name. */
  async labelNamed(name: string): Promise<Label> {
    const known = named(this.labels, name);
    if (known !== null) {
      return known;
    }
    const made = await createLabel(name.trim());
    this.labels = [...this.labels, made];
    return made;
  }

  async #do(what: () => Promise<void>): Promise<void> {
    this.failed = null;
    try {
      await what();
    } catch (error) {
      this.failed = error instanceof Error ? error.message : String(error);
    }
    await Promise.all([this.load(), feed.refresh()]);
  }
}

/** The album of the page. */
export const album = new Album();
