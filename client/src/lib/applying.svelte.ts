// Templates applied and flows run on pictures of the shelf, from the viewer of one or from what
// is chosen on the shelf: each picture is the first of an edit a template keeps, or where a run
// of a flow begins. What came of it is told where it was asked from.
import { tick } from "svelte";

import { applyTemplate, runFlow, type Flow, type Template } from "./api";
import { feed } from "./feed.svelte";
import { selection } from "./selection.svelte";

/** Where the pictures were asked from: the viewer of one, what is chosen on the shelf, or
 * the menu of one. */
export type From = "viewer" | "shelf" | "menu";

class Applying {
  /** The pictures a template or a flow is being chosen for, while it is. */
  asked = $state<{ ids: number[]; from: From } | null>(null);
  /** What came of the last one applied, where it was asked from. */
  told = $state<{ from: From; text: string; failed: boolean } | null>(null);
  #back: HTMLElement | null = null;

  /** Asks which template or flow to apply to `ids`. */
  open(ids: readonly number[], from: From): void {
    this.#back =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    this.told = null;
    this.asked = { ids: [...ids], from };
  }

  /** Closes the choosing; the keys go back to where they were. */
  close(): void {
    this.asked = null;
    const to = this.#back;
    this.#back = null;
    void tick().then(() => {
      if (to?.isConnected === true) {
        to.focus();
      }
    });
  }

  /** Applies `template` to each picture asked for. */
  async template(template: Template): Promise<void> {
    await this.#each(
      (id) => applyTemplate(template.id, id),
      (done) =>
        `型「${template.name}」を当てました（${done}枚に）。できた絵は棚に並びます`,
    );
  }

  /** Runs `flow` from each picture asked for. */
  async flow(flow: Flow): Promise<void> {
    await this.#each(
      (id) => runFlow(flow.id, id),
      (done) =>
        `流れ「${flow.name}」を始めました（${done}枚から）。進み具合は「型と流れ」に出ます`,
    );
  }

  async #each(
    ask: (id: number) => Promise<unknown>,
    tell: (done: number) => string,
  ): Promise<void> {
    const asked = this.asked;
    if (asked === null) {
      return;
    }
    const refused: string[] = [];
    for (const id of asked.ids) {
      try {
        await ask(id);
      } catch (error) {
        const why = error instanceof Error ? error.message : String(error);
        refused.push(asked.ids.length > 1 ? `${id}: ${why}` : why);
      }
    }
    const done = asked.ids.length - refused.length;
    this.told =
      refused.length === 0
        ? { from: asked.from, text: tell(done), failed: false }
        : {
            from: asked.from,
            text: `${done > 0 ? `${tell(done)}。` : ""}当てられませんでした: ${refused.join(" / ")}`,
            failed: true,
          };
    // what was chosen on the shelf is done with once all went
    if (asked.from === "shelf" && refused.length === 0) {
      selection.stop();
    }
    this.close();
    await feed.refresh();
  }
}

/** The templates applied and the flows run. */
export const applying = new Applying();
