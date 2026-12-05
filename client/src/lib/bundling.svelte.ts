// Pictures of the shelf given to a character: to one there is, chosen from the characters, or
// to a new one made with them. What came of it is told where it was asked for.
import { tick } from "svelte";

import { changeCharacter, type Character } from "./api";
import { appended } from "./characters";
import { selection } from "./selection.svelte";

/** Where the pictures were given from: the viewer of one, what is chosen on the shelf, or
 * the menu of one. */
export type From = "viewer" | "shelf" | "menu";

class Bundling {
  /** The pictures being given, where from, and whether a character is chosen for them or made
   * with them. */
  asked = $state<{
    ids: number[];
    from: From;
    step: "choose" | "create";
  } | null>(null);
  /** What came of the last pictures given, where they were given from. */
  told = $state<{ from: From; text: string; failed: boolean } | null>(null);
  /** What held the keys when it was asked for, to go back to. */
  #back: HTMLElement | null = null;

  /** Asks which character `ids` are added to. */
  add(ids: readonly number[], from: From): void {
    this.#ask(ids, from, "choose");
  }

  /** Makes a new character of `ids`. */
  create(ids: readonly number[], from: From): void {
    this.#ask(ids, from, "create");
  }

  #ask(ids: readonly number[], from: From, step: "choose" | "create") {
    if (this.asked === null) {
      this.#back =
        document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;
    }
    this.told = null;
    this.asked = { ids: [...ids], from, step };
  }

  /** Adds the pictures asked for to `character`, after those it holds. */
  async into(character: Character): Promise<void> {
    const asked = this.asked;
    if (asked === null) {
      return;
    }
    const next = appended(character.pictures, asked.ids);
    try {
      if (next.added > 0) {
        await changeCharacter(character.id, { pictures: next.pictures });
      }
      const already =
        next.already > 0 ? `（${next.already}枚は入っていました）` : "";
      this.#done(
        asked.from,
        next.added > 0
          ? `「${character.name}」へ${next.added}枚を足しました${already}`
          : `どの絵も「${character.name}」に入っています`,
      );
    } catch (error) {
      this.told = {
        from: asked.from,
        text: `足せませんでした: ${error instanceof Error ? error.message : String(error)}`,
        failed: true,
      };
      this.close();
    }
  }

  /** The new character made, or none. */
  made(saved: Character | null): void {
    const asked = this.asked;
    if (asked !== null && saved !== null) {
      this.#done(
        asked.from,
        `キャラクター「${saved.name}」を作りました（${saved.pictures.length}枚）`,
      );
    } else {
      this.close();
    }
  }

  #done(from: From, text: string) {
    this.told = { from, text, failed: false };
    if (from === "shelf") {
      selection.stop();
    }
    this.close();
  }

  /** Closes what was asked; the keys go back to where they were, else, the choosing over,
   * to the picture of the shelf they act on. */
  close(): void {
    this.asked = null;
    const to = this.#back;
    this.#back = null;
    void tick().then(() =>
      (to?.isConnected === true
        ? to
        : document.querySelector<HTMLElement>(
            '[data-region="finals"] [data-cell][tabindex="0"]',
          )
      )?.focus(),
    );
  }
}

/** The pictures given to a character. */
export const bundling = new Bundling();
