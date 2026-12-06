import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Pose } from "./lib/api";
import { form } from "./lib/draft.svelte";
import { emptyDraft } from "./lib/form";
import GachaForm from "./lib/GachaForm.svelte";
import { loadModels } from "./lib/models.svelte";
import PosesScreen from "./lib/PosesScreen.svelte";

// Mock Three.js viewport so DOM tests run without WebGL.
vi.mock("./lib/pose/skeleton", () => ({
  createPoseViewport: () => {
    throw new Error("no webgl in test DOM");
  },
}));

const SAMPLE_POSE: Pose = {
  id: 42,
  name: "見上げ立ち",
  reading: "みあげたち",
  pose_json: {
    version: 1,
    camera: { position: [0, 1.15, 2.8], target: [0, 0.95, 0], fov: 40 },
    actors: [
      {
        id: "actor-1",
        rig: "mannequin",
        root: { position: [0, 0, 0], rotation: [0, 0, 0, 1] },
        bones: {},
      },
    ],
  },
  tags: "standing, from below, full body",
  openpose_image: 101,
  depth_image: 102,
  normal_image: null,
  preview_image: 101,
  created: 1000,
  updated: 1000,
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

describe("PosesScreen and GachaForm pose integration", () => {
  let poses: Pose[];

  beforeEach(() => {
    poses = [{ ...SAMPLE_POSE }];
    form.draft = emptyDraft();
    window.localStorage.clear();

    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        const method = init?.method ?? "GET";
        if (url === "/api/models") {
          return jsonResponse({
            comfyui_error: null,
            inpaint: false,
            tools: [],
            models: [
              {
                id: "xl-one",
                family: "sdxl",
                name: "XL One",
                available: true,
                missing: [],
                recommended: {
                  width: 832,
                  height: 1216,
                  steps: 28,
                  cfg: 6,
                  sampler: "euler",
                  scheduler: "normal",
                },
                gacha: { cut: 0.3 },
                pictures: 0,
              },
            ],
            controlnets: [
              {
                id: "sdxl-union",
                family: "sdxl",
                name: "SDXL Union ProMax",
                kind: "union",
                types: ["openpose", "depth", "normal"],
                available: true,
                missing: [],
              },
            ],
          });
        }
        if (url.startsWith("/api/poses") && method === "GET") {
          const single = /^\/api\/poses\/(\d+)$/.exec(url);
          if (single) {
            const found = poses.find((p) => p.id === Number(single[1]));
            return found
              ? jsonResponse(found)
              : jsonResponse({ error: "not found" }, 404);
          }
          return jsonResponse({ poses });
        }
        if (url === "/api/poses" && method === "POST") {
          const body = JSON.parse(String(init?.body ?? "{}")) as Partial<Pose>;
          const created: Pose = {
            ...SAMPLE_POSE,
            id: 99,
            name: body.name ?? "New",
            tags: body.tags ?? "",
          };
          poses = [created, ...poses];
          return jsonResponse(created, 201);
        }
        if (url === "/api/prompts/preview" && method === "POST") {
          const body = JSON.parse(String(init?.body ?? "{}")) as {
            positive: string;
            apply_pose_tags?: boolean;
          };
          return jsonResponse({
            model: "xl-one",
            family: "sdxl",
            weights: true,
            positive: {
              items: [],
              sent:
                body.apply_pose_tags === false
                  ? body.positive
                  : `${body.positive}, standing, from below`,
              weights_left_out: false,
            },
            negative: { items: [], sent: "", weights_left_out: false },
          });
        }
        return jsonResponse({});
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("lists poses, opens the 3D editor, extracts a motion frame, and saves", async () => {
    render(PosesScreen);
    expect(await screen.findByText("見上げ立ち")).toBeTruthy();

    await fireEvent.click(
      screen.getByRole("button", { name: "新しく 3D ポーズを作る" }),
    );
    expect(
      await screen.findByRole("button", { name: "このフレームを切り出す" }),
    ).toBeTruthy();

    await fireEvent.click(
      screen.getByRole("button", { name: "このフレームを切り出す" }),
    );
    expect(screen.getByText(/ポーズとして切り出しました/)).toBeTruthy();

    const nameInput = screen.getByLabelText("ポーズ名") as HTMLInputElement;
    await fireEvent.input(nameInput, { target: { value: "新しい立ち" } });
    await fireEvent.click(screen.getByRole("button", { name: "保存" }));

    expect(await screen.findByText("新しい立ち")).toBeTruthy();
  });

  it("shows pose auxiliary tags on GachaForm and allows temporarily disabling them", async () => {
    await loadModels();
    form.applyPose(SAMPLE_POSE);
    expect(form.draft.pose_id).toBe(42);
    expect(form.draft.controlnets.length).toBe(2);
    expect(form.draft.controlnets[0].mode).toBe("openpose");
    expect(form.draft.controlnets[1].mode).toBe("depth");

    render(GachaForm);
    await waitFor(() => {
      expect(screen.getByText(/ポーズ補助タグ付与中/)).toBeTruthy();
    });
    expect(screen.getByText("standing, from below, full body")).toBeTruthy();

    const toggle = screen.getByLabelText("一時解除") as HTMLInputElement;
    expect(toggle.checked).toBe(false);
    expect(form.draft.apply_pose_tags).toBe(true);

    await fireEvent.click(toggle);
    expect(form.draft.apply_pose_tags).toBe(false);
  });

  it("focuses h1, keeps at most one primary button, and confirms pose deletion in ConfirmModal", async () => {
    let deleted = false;
    const baseFetch = globalThis.fetch;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        if (url === "/api/poses/42" && init?.method === "DELETE") {
          deleted = true;
          poses = [];
          return new Response(null, { status: 204 });
        }
        return baseFetch(input, init);
      }),
    );

    const { container } = render(PosesScreen);
    expect(await screen.findByText("見上げ立ち")).toBeTruthy();
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: "ポーズ", level: 1 }),
    );
    expect(container.querySelectorAll(".btn.primary").length).toBe(1);
    expect(container.querySelector(".btn.small")).toBeNull();

    await fireEvent.click(
      container.querySelector<HTMLButtonElement>("[data-delete-pose]")!,
    );
    const dialog = await screen.findByRole("dialog", { name: "ポーズを削除" });
    expect(deleted).toBe(false);
    expect(document.activeElement?.textContent?.trim()).toBe("キャンセル");
    await fireEvent.click(screen.getByRole("button", { name: "削除する" }));
    await waitFor(() => expect(deleted).toBe(true));
    expect(dialog.isConnected).toBe(false);
  });
});
