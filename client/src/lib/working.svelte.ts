// Pictures of the shelf a tool is asked to work on (twice as large, the background cut out),
// from the viewer of one, from what is chosen on the shelf or from the menu of one; what came of
// it is told there.
import { askTool, type ToolOptions, type ToolWork } from "./api";
import { feed } from "./feed.svelte";
import { models } from "./models.svelte";
import { toolFor, WORKS } from "./tools";

/** Where the pictures were asked from: the viewer of one, what is chosen on the shelf,
 * the menu of one, or the edit workbench. */
export type From = "viewer" | "shelf" | "menu" | "edit";

class Working {
  /** What came of what was asked last, where it was asked from. */
  told = $state<{ from: From; text: string; failed: boolean } | null>(null);
  sending = $state(false);

  /** Asks the tool that does `work` to work on each of `ids`, one after another; a picture
   * refused is told with the desk's reason, and the others go on. */
  async ask(
    work: ToolWork,
    ids: readonly number[],
    from: From,
    options?: ToolOptions,
    toolId?: string,
  ): Promise<boolean> {
    const tool =
      toolId !== undefined
        ? (models.tools.find((one) => one.id === toolId && one.does === work) ??
          null)
        : toolFor(models.tools, work);
    if (tool === null || !tool.available || this.sending || ids.length === 0) {
      return false;
    }
    this.sending = true;
    this.told = null;
    const refused: string[] = [];
    try {
      for (const id of ids) {
        try {
          await askTool(work, id, tool.id, options);
        } catch (error) {
          const why = error instanceof Error ? error.message : String(error);
          refused.push(ids.length > 1 ? `${id}: ${why}` : why);
        }
      }
    } finally {
      this.sending = false;
    }
    const asked = ids.length - refused.length;
    const name =
      work === "upscale" && options?.scale === 4 ? "4倍化" : WORKS[work].made;
    this.told =
      refused.length === 0
        ? {
            from,
            text: `${name}を頼みました（${asked}枚）。できた絵は棚に並びます`,
            failed: false,
          }
        : {
            from,
            text: `${asked > 0 ? `${asked}枚は頼みました。` : ""}頼めませんでした: ${refused.join(" / ")}`,
            failed: true,
          };
    await feed.refresh();
    return refused.length === 0;
  }
}

/** The pictures the tools are asked to work on. */
export const working = new Working();
