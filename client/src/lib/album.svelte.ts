// The album as the page knows it: which pictures of the shelf are in it, its labels, and what
// the page does to them: a picture put in or taken out, labels put on a few pictures at once
// (a label named anew is made) or taken off them.
import { SvelteSet } from "svelte/reactivity";

import {
  createLabel,
  fetchAlbum,
  fetchLabels,
  putInAlbum,
  putLabel,
  takeLabel,
  takeOutOfAlbum,
  type Label,
} from "./api";
import { named } from "./labeling";

/** How many pictures of the album are read at once, to know which are in it. */
const PAGE = 200;

class Album {
  /** The pictures of the shelf in the album. */
  ids = new SvelteSet<number>();
  labels = $state<Label[]>([]);
  /** How many pictures the album holds. */
  count = $state(0);
  /** Why the last change could not be made. */
  failed = $state<string | null>(null);

  /** Reads the labels, and which pictures are in the album, a page at a time. */
  async load(): Promise<void> {
    try {
      const read = await fetchLabels();
      this.labels = read.labels;
      this.count = read.album;
      const ids: number[] = [];
      for (let offset = 0; offset < read.album; offset += PAGE) {
        const page = await fetchAlbum([], offset, PAGE);
        ids.push(...page.pictures.map((picture) => picture.id));
        if (page.pictures.length < PAGE) {
          break;
        }
      }
      this.ids.clear();
      for (const id of ids) {
        this.ids.add(id);
      }
    } catch {
      // read again on the next change
    }
  }

  /** Reads the labels again, with how many each bears. */
  async reload(): Promise<void> {
    try {
      const read = await fetchLabels();
      this.labels = read.labels;
      this.count = read.album;
    } catch {
      // read again on the next change
    }
  }

  has(id: number): boolean {
    return this.ids.has(id);
  }

  /** Puts picture `id` in the album, or takes it out. */
  async toggle(id: number): Promise<void> {
    await this.#do(async () => {
      if (this.ids.has(id)) {
        await takeOutOfAlbum(id);
        this.ids.delete(id);
      } else {
        await putInAlbum(id);
        this.ids.add(id);
      }
    });
  }

  /** Puts `ids` in the album, those not in it. */
  async add(ids: readonly number[]): Promise<void> {
    await this.#do(async () => {
      for (const id of ids) {
        if (!this.ids.has(id)) {
          await putInAlbum(id);
          this.ids.add(id);
        }
      }
    });
  }

  /** Takes `ids` out of the album. */
  async remove(ids: readonly number[]): Promise<void> {
    await this.#do(async () => {
      for (const id of ids) {
        await takeOutOfAlbum(id);
        this.ids.delete(id);
      }
    });
  }

  /** Puts the label named `name` on each of `ids` (and them in the album): a name no label has
   * makes one. Answers the label. */
  async label(ids: readonly number[], name: string): Promise<Label | null> {
    let label: Label | null = null;
    await this.#do(async () => {
      label = named(this.labels, name) ?? (await createLabel(name.trim()));
      for (const id of ids) {
        await putLabel(id, (label as Label).id);
        this.ids.add(id);
      }
    });
    return label;
  }

  /** Takes label `label` off each of `ids`. */
  async unlabel(ids: readonly number[], label: number): Promise<void> {
    await this.#do(async () => {
      for (const id of ids) {
        await takeLabel(id, label);
      }
    });
  }

  async #do(what: () => Promise<void>): Promise<void> {
    this.failed = null;
    try {
      await what();
    } catch (error) {
      this.failed = error instanceof Error ? error.message : String(error);
    }
    await this.reload();
  }
}

/** The album of the page. */
export const album = new Album();
