// The templates of edits and the flows of them, told in one place: what a template does, the
// template an edit makes, the flows that take one, and where a run of a flow stands.
import type { Flow, Run, StepState, Template } from "./api";
import { WORKS } from "./tools";
import { stateName } from "./words";

/** The parts of the screen of the templates, one shown at a time: the templates, the flows of
 * them, and the flows that were run. */
export const PARTS = ["templates", "flows", "runs"] as const;
export type Part = (typeof PARTS)[number];
export const PART_STORAGE_KEY = "image-desk:templates-part";

/** The part to show for what the browser kept (`stored`): the templates when it kept none. */
export function partOf(stored: string | null): Part {
  return PARTS.find((part) => part === stored) ?? "templates";
}

/** What `template` does: the model it edits by (`modelName`) and its instruction, or the
 * work of its tool. */
export function whatItDoes(template: Template, modelName: string): string {
  if (template.tool !== null) {
    return `${WORKS[template.tool].made}（道具）`;
  }
  const said = template.prompt.split("\n")[0].trim();
  return said === "" ? modelName : `${modelName}・${said}`;
}

/** The template an edit makes: its model, instruction, the pictures after the first (which
 * the template is applied to) and how many it makes. */
export function fromEdit(draft: {
  model: string | null;
  inputs: readonly number[];
  prompt: string;
  count: number | null;
  magicPrompt?: boolean;
  snapback?: boolean;
}): {
  model: string | null;
  prompt: string;
  references: number[];
  count: number;
  magicPrompt?: boolean;
  snapback?: boolean;
} {
  return {
    model: draft.model,
    prompt: draft.prompt,
    references: draft.inputs.slice(1),
    count: draft.count ?? 1,
    ...(draft.magicPrompt === false ? { magicPrompt: false } : {}),
    ...(draft.snapback === false ? { snapback: false } : {}),
  };
}

/** The names of the flows of `flows` that take template `id`. */
export function taking(flows: readonly Flow[], id: number): string[] {
  return flows
    .filter((flow) => flow.steps.some((step) => step.template === id))
    .map((flow) => flow.name);
}

/** How many of the steps of `run` are done, of all. */
export function progress(run: Run): string {
  const done = run.steps.filter((step) => step.state === "done").length;
  return `${done}/${run.steps.length}段`;
}

/** Where a step of a run stands. */
export function stepName(state: StepState): string {
  return state === "pending"
    ? "前の段待ち"
    : state === "skipped"
      ? "頼んでいない"
      : stateName(state);
}

/** How many pictures an edit asked of the models `ids` at once can take: as many as the one
 * that takes fewest. */
export function sharedLimit(
  models: readonly { id: string; pictures?: number }[],
  ids: readonly string[],
): number {
  const limits = ids.map(
    (id) => models.find((model) => model.id === id)?.pictures ?? 0,
  );
  return limits.length === 0 ? 0 : Math.min(...limits);
}
