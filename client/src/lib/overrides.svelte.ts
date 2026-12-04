// The user's overrides of the tags: listed the last changed first, kept and let go of.
import {
  deleteOverride,
  fetchOverrides,
  fetchTagCategories,
  putOverride,
  type TagCategory,
  type TagDetail,
} from "./api";
import { sent } from "./tagwords";

export class Overrides {
  list = $state<TagDetail[]>([]);
  state = $state<"loading" | "error" | "ready">("loading");
  /** The categories of the tags, to choose a slot from, once read. */
  categories = $state<TagCategory[]>([]);

  async load(): Promise<void> {
    try {
      this.list = await fetchOverrides();
      this.state = "ready";
    } catch {
      this.state = "error";
    }
  }

  async loadCategories(): Promise<void> {
    try {
      this.categories = await fetchTagCategories();
    } catch {
      // the slot can still be left to the dictionary
    }
  }

  /** Keeps `values` for tag `name` over the dictionary's: none given lets go of what was kept.
   * Throws what the desk refused. */
  async save(
    name: string,
    values: { ja: string; reading: string; slot: string },
  ): Promise<void> {
    const kept = sent(values);
    if (kept !== null) {
      await putOverride(name, kept);
    } else if (this.list.some((tag) => tag.name === name)) {
      await deleteOverride(name);
    }
    await this.load();
  }

  /** Makes a word of the user's own, `name` as a tag is named, with `values`. Throws what the
   * desk refused. */
  async make(
    name: string,
    values: { ja: string; reading: string; slot: string },
  ): Promise<void> {
    await putOverride(
      name.trim().toLowerCase().replace(/\s+/g, "_"),
      sent(values) ?? {},
    );
    await this.load();
  }

  /** Lets go of the override of tag `name`. Throws what the desk refused. */
  async remove(name: string): Promise<void> {
    await deleteOverride(name);
    await this.load();
  }
}

/** The overrides of the page. */
export const overrides = new Overrides();
