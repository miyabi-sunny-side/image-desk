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
import { go, openModels3dForCharacter, router } from "./lib/router.svelte";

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
    has_raw: true,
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
    vi.useRealTimers();
    vi.restoreAllMocks();
    go("gacha");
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

  it("allows mesh-only generation with rig_backend=none when rigging tools are unavailable", async () => {
    let generatedPayload: Record<string, unknown> | null = null;
    mockFetch({
      "GET /api/models": () =>
        jsonResp({
          comfyui_error: null,
          inpaint: false,
          models: [],
          tools: [
            {
              id: "trellis2",
              kind: "trellis2",
              does: "mesh3d",
              name: "TRELLIS.2",
              available: true,
              missing: [],
              nodes: true,
            },
            {
              id: "unirig",
              kind: "unirig",
              does: "rig3d",
              name: "UniRig",
              available: false,
              missing: ["unirig/skeleton.safetensors"],
              nodes: false,
            },
            {
              id: "mia",
              kind: "make-it-animatable",
              does: "rig3d",
              name: "Make-It-Animatable",
              available: false,
              missing: ["make_it_animatable/joints.pth"],
              nodes: false,
            },
          ],
          controlnets: [],
        }),
      "GET /api/models-3d": () => jsonResp({ models: [] }),
      "GET /api/characters": () => jsonResp({ characters: [] }),
      "GET /api/finals": () =>
        jsonResp({
          finals: [
            {
              id: 5,
              state: "done",
              gacha: 1,
              candidate: 0,
              created: 1,
              recipe: null,
              error: null,
              album: false,
              labels: [],
              source: null,
              name: "Ref",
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
            id: 9,
            name: "Mesh Only",
            mesh_backend: "trellis2",
            rig_backend: "none",
            rigged: false,
            state: "waiting",
          }),
          202,
        );
      },
    });
    await loadModels();

    render(Models3dScreen);
    await waitFor(() => {
      expect(
        document.querySelector<HTMLButtonElement>("[data-open-create-3d]"),
      ).toBeTruthy();
    });
    await fireEvent.click(
      document.querySelector<HTMLButtonElement>("[data-open-create-3d]")!,
    );
    await waitFor(() => {
      expect(screen.getByPlaceholderText("例: キャラA 3D")).toBeTruthy();
    });
    await fireEvent.input(screen.getByPlaceholderText("例: キャラA 3D"), {
      target: { value: "Mesh Only" },
    });
    const submitBtn = document.querySelector<HTMLButtonElement>(
      "[data-submit-generate-3d]",
    )!;
    expect(submitBtn.disabled).toBe(false);
    await fireEvent.click(submitBtn);
    await waitFor(() => {
      expect(generatedPayload?.rig_backend).toBe("none");
      expect(generatedPayload?.mesh_backend).toBe("trellis2");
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

  it("hides re-rig button for imported models without raw.glb and shows preview.webp for turnaround-derived models", async () => {
    mockFetch({
      "GET /api/models-3d": () =>
        jsonResp({
          models: [
            sampleModel({
              id: 11,
              name: "Imported VRM",
              source_picture: null,
              source_turnaround: null,
              mesh_backend: "import",
              rig_backend: "none",
              format: "vrm",
              rigged: true,
              has_raw: false,
              state: "ready",
            }),
            sampleModel({
              id: 12,
              name: "Turnaround Alice",
              source_picture: null,
              source_turnaround: 7,
              mesh_backend: "hunyuan3d",
              rig_backend: "unirig",
              format: "fbx",
              rigged: true,
              has_raw: true,
              state: "ready",
            }),
          ],
        }),
      "GET /api/characters": () => jsonResp({ characters: [] }),
    });

    render(Models3dScreen);
    await waitFor(() => {
      expect(screen.getByText("Imported VRM")).toBeTruthy();
      expect(screen.getByText("Turnaround Alice")).toBeTruthy();
    });

    // Externally imported model without raw.glb must NOT render a re-rig button.
    expect(
      document.querySelector('[data-model3d-id="11"] [data-rerig-model]'),
    ).toBeNull();
    // Generated model with raw.glb renders its re-rig button.
    expect(
      document.querySelector('[data-model3d-id="12"] [data-rerig-model]'),
    ).not.toBeNull();

    // Turnaround-derived 3D model renders preview.webp and falls back to turnaround frame 0 on error.
    const img = document.querySelector<HTMLImageElement>(
      '[data-model3d-id="12"] img.thumb',
    );
    expect(img).not.toBeNull();
    expect(img?.getAttribute("src")).toBe("/api/models-3d/12/preview");
    await fireEvent.error(img!);
    await waitFor(() => {
      expect(img?.getAttribute("src")).toBe("/api/turnarounds/7/frames/0");
    });
  });

  it("auto-refreshes in-progress 3D models via polling until settled and preserves character filter", async () => {
    vi.useFakeTimers();
    let polls = 0;
    const requestedUrls: string[] = [];
    vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      requestedUrls.push(url);
      if (url.startsWith("/api/models-3d")) {
        polls += 1;
        const state = polls === 1 ? "meshing" : "ready";
        return jsonResp({
          models: [
            sampleModel({
              id: 20,
              name: "Polling Model",
              character_id: 5,
              state,
              rigged: state === "ready",
              has_raw: state === "ready",
            }),
          ],
        });
      }
      if (url === "/api/characters") {
        return jsonResp({
          characters: [
            {
              id: 5,
              name: "ミカ",
              reading: "みか",
              memo: "",
              pictures: [],
              created: 1,
              updated: 1,
            },
          ],
        });
      }
      return jsonResp({});
    });

    openModels3dForCharacter(5);
    render(Models3dScreen);
    await waitFor(() => {
      expect(screen.getByText("メッシュ生成中")).toBeTruthy();
    });
    expect(requestedUrls).toContain("/api/models-3d?character_id=5");
    expect(
      (screen.getByLabelText("キャラクターで絞り込み") as HTMLSelectElement)
        .value,
    ).toBe("5");

    // Advance one poll interval -> transitions to ready and stops further polling.
    await vi.advanceTimersByTimeAsync(2100);
    await waitFor(() => {
      expect(screen.getByText("利用可能")).toBeTruthy();
    });
    const pollsWhenSettled = polls;
    await vi.advanceTimersByTimeAsync(6000);
    expect(polls).toBe(pollsWhenSettled);
  });

  it("enforces single primary button, screen-bar h1 focus, shared Modal, and separated PoseEditor model selector", async () => {
    mockFetch({
      "GET /api/models-3d": () =>
        jsonResp({ models: [sampleModel({ id: 1 }), sampleModel({ id: 2 })] }),
      "GET /api/characters": () => jsonResp({ characters: [] }),
      "GET /api/finals": () => jsonResp({ finals: [] }),
      "GET /api/turnarounds": () => jsonResp({ turnarounds: [] }),
    });

    const { container } = render(Models3dScreen);
    await waitFor(() => {
      expect(container.querySelectorAll("[data-model3d-id]").length).toBe(2);
    });

    expect(container.querySelector(".screen-bar")).toBeTruthy();
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: "3D モデル", level: 1 }),
    );
    expect(container.querySelectorAll(".btn.primary").length).toBe(1);
    expect(container.querySelector(".btn.small")).toBeNull();

    // Create modal uses shared Modal (aria-modal="true") and closes on Escape
    await fireEvent.click(
      container.querySelector<HTMLButtonElement>("[data-open-create-3d]")!,
    );
    const createDialog = await screen.findByRole("dialog", {
      name: "画像 / ターンアラウンドから 3D モデルを作成",
    });
    expect(createDialog.getAttribute("aria-modal")).toBe("true");
    await fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", {
          name: "画像 / ターンアラウンドから 3D モデルを作成",
        }),
      ).toBeNull(),
    );

    // PoseEditor separates the 3D model selector from the FK/IK mode group
    cleanup();
    render(PoseEditor, { oncancel: () => {} });
    const modeGroup = screen.getByRole("group", { name: "編集モード" });
    expect(modeGroup.querySelector("select")).toBeNull();
    expect(
      [...modeGroup.querySelectorAll("button")].map((b) =>
        b.textContent?.trim(),
      ),
    ).toEqual(["FK 回転", "IK ドラッグ"]);
    expect(document.querySelector("[data-pose-model-select]")).toBeTruthy();
  });
});
