import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Model3d, Tool } from "./lib/api";
import { loadModels } from "./lib/models.svelte";
import Models3dScreen from "./lib/Models3dScreen.svelte";
import PoseEditor from "./lib/PoseEditor.svelte";
import { router } from "./lib/router.svelte";

const TOOLS_READY: Tool[] = [
  {
    id: "trellis2",
    kind: "trellis2",
    does: "mesh_3d",
    name: "TRELLIS.2",
    available: true,
    missing: [],
    nodes: true,
  },
  {
    id: "hunyuan3d",
    kind: "hunyuan3d",
    does: "mesh_3d",
    name: "Hunyuan3D",
    available: true,
    missing: [],
    nodes: true,
  },
  {
    id: "unirig",
    kind: "unirig",
    does: "rig_3d",
    name: "UniRig",
    available: true,
    missing: [],
    nodes: true,
  },
  {
    id: "mia",
    kind: "make-it-animatable",
    does: "rig_3d",
    name: "Make-It-Animatable",
    available: true,
    missing: [],
    nodes: true,
  },
];

function sampleModel(overrides: Partial<Model3d> = {}): Model3d {
  return {
    id: 3,
    name: "Alice 3D",
    reading: "ありす",
    character_id: 1,
    source_picture: 10,
    source_turnaround: null,
    mesh_backend: "trellis2",
    rig_backend: "unirig",
    format: "fbx",
    rigged: true,
    state: "ready",
    error: null,
    created: 100,
    updated: 200,
    ...overrides,
  };
}

function jsonResp(data: unknown, status = 200) {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function mockFetch(
  handlers: Record<
    string,
    (init?: RequestInit) => Response | Promise<Response>
  >,
) {
  return vi
    .spyOn(globalThis, "fetch")
    .mockImplementation(async (input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      const method = (init?.method ?? "GET").toUpperCase();
      const key = `${method} ${url}`;
      const matched =
        handlers[key] ??
        Object.entries(handlers).find(([k]) => key.startsWith(k))?.[1];
      if (!matched) {
        return jsonResp({});
      }
      return matched(init);
    });
}

describe("Models3dScreen & PoseEditor 3D model integration", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("creates via modal with rig radio choice, re-rigs, opens in PoseEditor, and deletes with confirmation", async () => {
    let generatedPayload: Record<string, unknown> | null = null;
    let rerigPayload: Record<string, unknown> | null = null;
    let deleted = false;

    mockFetch({
      "GET /api/models-3d": () => jsonResp({ models: [sampleModel()] }),
      "GET /api/models": () =>
        jsonResp({
          comfyui_error: null,
          inpaint: false,
          models: [],
          tools: TOOLS_READY,
          controlnets: [],
        }),
      "GET /api/characters": () =>
        jsonResp({
          characters: [
            {
              id: 1,
              name: "アリス",
              reading: "ありす",
              memo: "",
              pictures: [],
              created: 1,
              updated: 1,
            },
          ],
        }),
      "GET /api/finals": () =>
        jsonResp({
          finals: [
            {
              id: 10,
              gacha: 1,
              candidate: 1,
              seed: 1,
              state: "done",
              error: null,
              created: 1,
              started: 1,
              finished: 2,
              small: "/api/finals/10/small",
              picture: "/api/finals/10/picture",
              recipe: null,
            },
          ],
        }),
      "GET /api/turnarounds": () => jsonResp({ turnarounds: [] }),
      "POST /api/models-3d/generate": (init) => {
        generatedPayload = JSON.parse(String(init?.body ?? "{}")) as Record<
          string,
          unknown
        >;
        return jsonResp(
          sampleModel({
            id: 4,
            name: String(generatedPayload.name),
            rig_backend: "make-it-animatable",
            state: "waiting",
            rigged: false,
          }),
          202,
        );
      },
      "POST /api/models-3d/3/rig": (init) => {
        rerigPayload = JSON.parse(String(init?.body ?? "{}")) as Record<
          string,
          unknown
        >;
        return jsonResp(
          sampleModel({
            rig_backend: "make-it-animatable",
            state: "rigging",
          }),
          202,
        );
      },
      "DELETE /api/models-3d/3": () => {
        deleted = true;
        return new Response(null, { status: 204 });
      },
    });
    await loadModels();

    render(Models3dScreen);
    await waitFor(() => {
      expect(screen.getByText("Alice 3D")).toBeTruthy();
    });

    // Open create modal, choose Make-It-Animatable radio, submit
    await fireEvent.click(
      document.querySelector<HTMLButtonElement>("[data-open-create-3d]")!,
    );
    await waitFor(() => {
      expect(screen.getByPlaceholderText("例: キャラA 3D")).toBeTruthy();
    });
    await fireEvent.input(screen.getByPlaceholderText("例: キャラA 3D"), {
      target: { value: "Bob 3D" },
    });
    const miaRadio = screen.getByLabelText(/Make-It-Animatable/);
    await fireEvent.click(miaRadio);
    await fireEvent.click(
      document.querySelector<HTMLButtonElement>("[data-submit-generate-3d]")!,
    );
    await waitFor(() => {
      expect(generatedPayload?.name).toBe("Bob 3D");
      expect(generatedPayload?.rig_backend).toBe("make-it-animatable");
      expect(screen.getByText("Bob 3D")).toBeTruthy();
    });

    // Re-rig model #3
    const rerigBtn = document.querySelector<HTMLButtonElement>(
      '[data-model3d-id="3"] [data-rerig-model]',
    )!;
    await fireEvent.click(rerigBtn);
    await fireEvent.click(
      document.querySelector<HTMLButtonElement>("[data-confirm-rerig]")!,
    );
    await waitFor(() => {
      expect(rerigPayload?.rig_backend).toBe("make-it-animatable");
    });

    // Open in PoseEditor routes to `/poses` with poseModelId = 3
    cleanup();
    render(Models3dScreen);
    await waitFor(() => {
      expect(screen.getByText("Alice 3D")).toBeTruthy();
    });
    await fireEvent.click(
      document.querySelector<HTMLButtonElement>(
        '[data-model3d-id="3"] [data-open-in-pose-editor]',
      )!,
    );
    expect(router.screen).toBe("poses");
    expect(router.poseModelId).toBe(3);

    // Delete with confirmation modal
    await fireEvent.click(
      document.querySelector<HTMLButtonElement>(
        '[data-model3d-id="3"] [data-delete-model3d]',
      )!,
    );
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "削除する" })).toBeTruthy();
    });
    await fireEvent.click(screen.getByRole("button", { name: "削除する" }));
    await waitFor(() => {
      expect(deleted).toBe(true);
    });
  });

  it("lists ready rigged 3D models in PoseEditor model selector", async () => {
    mockFetch({
      "GET /api/models-3d": () =>
        jsonResp({
          models: [
            sampleModel({
              id: 3,
              name: "Alice 3D",
              state: "ready",
              rigged: true,
            }),
            sampleModel({
              id: 5,
              name: "Unrigged",
              state: "ready",
              rigged: false,
            }),
          ],
        }),
    });

    render(PoseEditor, { oncancel: () => {} });
    await waitFor(() => {
      const sel = document.querySelector<HTMLSelectElement>(
        "[data-pose-model-select]",
      );
      expect(sel?.textContent).toContain("Alice 3D (FBX)");
      expect(sel?.textContent).not.toContain("Unrigged");
    });
  });
});
