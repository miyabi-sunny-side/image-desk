import { describe, expect, it } from "vitest";

import type { Flow, Run, Template } from "./api";
import {
  fromEdit,
  partOf,
  progress,
  sharedLimit,
  stepName,
  taking,
  whatItDoes,
} from "./templating";

const template = (more: Partial<Template>): Template => ({
  id: 1,
  name: "Evening",
  reading: null,
  model: "many-edit",
  prompt: "make it evening",
  references: [],
  count: 2,
  tool: null,
  tool_id: null,
  created: 1,
  updated: 1,
  ...more,
});

describe("the parts of the screen of the templates", () => {
  it("are shown one at a time: the one kept, else the templates", () => {
    expect(partOf("flows")).toBe("flows");
    expect(partOf("runs")).toBe("runs");
    expect(partOf("templates")).toBe("templates");
    // nothing kept yet, or something an older page kept
    expect(partOf(null)).toBe("templates");
    expect(partOf("history")).toBe("templates");
  });
});

describe("the templates", () => {
  it("tell what they do: the model and the instruction, or the work of a tool", () => {
    expect(whatItDoes(template({}), "Many Edit")).toBe(
      "Many Edit・make it evening",
    );
    expect(
      whatItDoes(template({ model: null, prompt: "", tool: "cutout" }), ""),
    ).toBe("背景の切り抜き（道具）");
  });

  it("are made of what the edit holds: its model, instruction, pictures after the first, count", () => {
    expect(
      fromEdit({
        model: "many-edit",
        inputs: [4, 5, 6],
        prompt: "make it evening",
        count: 3,
      }),
    ).toEqual({
      model: "many-edit",
      prompt: "make it evening",
      references: [5, 6],
      count: 3,
    });
    expect(
      fromEdit({
        model: "ideogram-4.6-realism",
        inputs: [4],
        prompt: "oil painting style",
        count: 2,
        magicPrompt: false,
        snapback: false,
      }),
    ).toEqual({
      model: "ideogram-4.6-realism",
      prompt: "oil painting style",
      references: [],
      count: 2,
      magicPrompt: false,
      snapback: false,
    });
  });

  it("tell the flows that take one", () => {
    const flows: Flow[] = [
      {
        id: 1,
        name: "A",
        reading: null,
        steps: [{ template: 1, name: "x" }],
        created: 1,
        updated: 1,
      },
      {
        id: 2,
        name: "B",
        reading: null,
        steps: [{ template: 2, name: "y" }],
        created: 1,
        updated: 1,
      },
      {
        id: 3,
        name: "C",
        reading: null,
        steps: [
          { template: 2, name: "y" },
          { template: 1, name: "x" },
        ],
        created: 1,
        updated: 1,
      },
    ];
    expect(taking(flows, 1)).toEqual(["A", "C"]);
    expect(taking(flows, 9)).toEqual([]);
  });
});

describe("a run of a flow", () => {
  const step = (state: Run["steps"][number]["state"]) => ({
    template: 1,
    name: "s",
    does: "edit" as const,
    model: "m",
    edit: null,
    picture: null,
    picture_deleted: false,
    state,
  });

  it("tells how many of its steps are done", () => {
    const run = (states: Run["steps"][number]["state"][]): Run => ({
      id: 1,
      flow: 1,
      name: "f",
      picture: 1,
      picture_deleted: false,
      state: "running",
      error: null,
      steps: states.map(step),
      created: 1,
      updated: 1,
    });
    expect(progress(run(["done", "running", "pending"]))).toBe("1/3段");
    expect(progress(run(["done", "done"]))).toBe("2/2段");
  });

  it("names where each step stands, one not begun as waiting for the one before", () => {
    expect(stepName("pending")).toBe("前の段待ち");
    expect(stepName("running")).toBe("生成中");
    expect(stepName("done")).toBe("完成");
  });

  it("names a step the run stopped before as never asked for", () => {
    expect(stepName("skipped")).toBe("頼んでいない");
  });
});

describe("the models an edit is asked of at once", () => {
  it("take as many pictures as the one that takes fewest", () => {
    const models = [
      { id: "a", pictures: 16 },
      { id: "b", pictures: 2 },
      { id: "c", pictures: 8 },
    ];
    expect(sharedLimit(models, ["a"])).toBe(16);
    expect(sharedLimit(models, ["a", "c"])).toBe(8);
    expect(sharedLimit(models, ["a", "b", "c"])).toBe(2);
    expect(sharedLimit(models, [])).toBe(0);
  });
});
