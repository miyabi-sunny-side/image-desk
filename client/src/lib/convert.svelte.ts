// A prompt converted between tags and words, or an instruction of an edit into English, by the
// LLM of the server, when the user asks: the field is written as typing would, so that the
// undo takes the prompt before back.
import { convertPrompt } from "./api";
import { write } from "./editing";
import { fields } from "./fields.svelte";

class Converting {
  /** What the prompt is being converted to, while it is. */
  to = $state<"words" | "tags" | "instruction" | null>(null);
  /** Why the last conversion could not be done. */
  failure = $state<string | null>(null);

  /** Converts the prompt field to `to`. */
  async convert(to: "words" | "tags" | "instruction"): Promise<void> {
    const field = fields.element("positive");
    if (field === null || this.to !== null || field.value.trim() === "") {
      return;
    }
    this.to = to;
    this.failure = null;
    try {
      const answer = await convertPrompt(field.value, to);
      write(field, {
        from: 0,
        to: field.value.length,
        insert: answer.text,
        caret: answer.text.length,
      });
    } catch (error) {
      this.failure = `変換できませんでした: ${
        error instanceof Error ? error.message : String(error)
      }`;
    } finally {
      this.to = null;
    }
  }
}

export const converting = new Converting();
