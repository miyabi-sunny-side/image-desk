import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Model } from "./api";
import ModelPicker from "./ModelPicker.svelte";
import { MODEL_STORAGE_KEY } from "./models.svelte";

function model(
  id: string,
  family: string,
  name: string,
  missing: string[] = [],
): Model {
  return {
    id,
    family,
    name,
    available: missing.length === 0,
    missing,
    recommended: {
      width: 1024,
      height: 1024,
      steps: 30,
      cfg: 4.5,
      sampler: "er_sde",
      scheduler: "simple",
    },
    gacha: { cut: 0.3 },
  };
}

const LIST = [
  model("sample-xl", "sdxl", "Sample XL", [
    "checkpoints/sample-xl.safetensors",
  ]),
  model("sample-turbo", "anima", "Sample Turbo"),
  model("sample-fine", "anima", "Sample Fine"),
  model("sample-moss", "moss-image", "Sample MOSS", [
    "diffusion_models/sample-moss.safetensors",
    "text_encoders/sample-te.safetensors",
  ]),
];

function answer(payload: unknown, status = 200): Response {
  return new Response(JSON.stringify(payload), { status });
}

function select(): HTMLSelectElement {
  return screen.getByRole("combobox", { name: "モデル" });
}

function option(name: RegExp): HTMLOptionElement {
  return screen.getByRole("option", { name }) as HTMLOptionElement;
}

describe("ModelPicker", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("offers every model under its family and lets only the installed ones be chosen", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn<typeof fetch>()
        .mockResolvedValue(answer({ comfyui_error: null, models: LIST })),
    );
    render(ModelPicker);
    expect(screen.getByText("読み込み中…")).toBeTruthy();

    await waitFor(() => expect(select().value).toBe("sample-turbo"));
    const groups = [...select().querySelectorAll("optgroup")].map((group) => [
      group.label,
      [...group.querySelectorAll("option")].map((o) => o.textContent?.trim()),
    ]);
    expect(groups).toEqual([
      ["SDXL", ["Sample XL（未導入）"]],
      ["Anima", ["Sample Turbo", "Sample Fine"]],
      ["MOSS-Image", ["Sample MOSS（未導入）"]],
    ]);
    expect(option(/Sample XL/).disabled).toBe(true);
    expect(option(/Sample MOSS/).disabled).toBe(true);
    expect(option(/Sample Fine/).disabled).toBe(false);

    await fireEvent.change(select(), { target: { value: "sample-fine" } });
    expect(select().value).toBe("sample-fine");
    expect(localStorage.getItem(MODEL_STORAGE_KEY)).toBe("sample-fine");
  });

  it("tells what the models that cannot be chosen lack, out of the way", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn<typeof fetch>()
        .mockResolvedValue(answer({ comfyui_error: null, models: LIST })),
    );
    render(ModelPicker);

    const summary = await screen.findByText("未導入 2");
    const details = summary.closest("details");
    expect(details?.open).toBe(false);
    expect(details?.textContent).toContain("Sample MOSS");
    expect(details?.textContent).toContain(
      "text_encoders/sample-te.safetensors",
    );
    expect(details?.textContent).not.toContain("Sample Turbo");
  });

  it("tells a ComfyUI that does not answer and asks again on retry", async () => {
    const none = LIST.map((m) => ({ ...m, available: false }));
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(
        answer({ comfyui_error: "connection refused", models: none }),
      )
      .mockResolvedValueOnce(answer({ comfyui_error: null, models: LIST }));
    vi.stubGlobal("fetch", fetchMock);
    render(ModelPicker);

    expect(await screen.findByText("ComfyUI に接続できません")).toBeTruthy();
    expect(screen.getByText("connection refused")).toBeTruthy();
    expect(select().value).toBe("");
    expect(option(/使えるモデルがありません/).disabled).toBe(true);
    expect(screen.queryByText(/^未導入/)).toBeNull();

    await fireEvent.click(screen.getByRole("button", { name: "再試行" }));
    await waitFor(() => expect(select().value).toBe("sample-turbo"));
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(screen.queryByText("ComfyUI に接続できません")).toBeNull();
  });

  it("tells a list that did not come and asks again on retry", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn<typeof fetch>()
        .mockResolvedValueOnce(answer("", 500))
        .mockResolvedValueOnce(answer({ comfyui_error: null, models: LIST })),
    );
    render(ModelPicker);

    expect(
      await screen.findByText("モデルの一覧を読み込めませんでした"),
    ).toBeTruthy();
    expect(screen.queryByRole("combobox")).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "再試行" }));
    await waitFor(() => expect(select().value).toBe("sample-turbo"));
  });
});
