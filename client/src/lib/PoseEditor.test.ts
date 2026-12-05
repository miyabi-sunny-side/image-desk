import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/svelte";
import * as THREE from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import PoseEditor from "./PoseEditor.svelte";
import type { PoseCamera, PoseDocument } from "./pose/schema";

const createViewportSpy = vi.fn();
const setCustomModelSpy = vi.fn<
  (
    url: string,
    format: "glb" | "fbx" | "vrm",
    modelId?: number,
  ) => Promise<void>
>(async () => {});
const clearCustomModelSpy = vi.fn();
const setCameraSpy = vi.fn<(cam: PoseCamera) => void>();
const updateBeforeRenderSpy = vi.fn();
const fakeCustomRoot = new THREE.Group();
let lastDoc: PoseDocument | null = null;

const renderPoseMapsSpy = vi.fn<
  (
    rig: unknown,
    camera: unknown,
    width: number,
    height: number,
    options: {
      customRoot?: THREE.Object3D | null;
      beforeRender?: () => void;
    },
  ) => Promise<{ openpose: Blob; depth: Blob; preview: Blob }>
>(async () => ({
  openpose: new Blob([new Uint8Array([1, 2, 3])], { type: "image/png" }),
  depth: new Blob([new Uint8Array([4, 5, 6])], { type: "image/png" }),
  preview: new Blob([new Uint8Array([7, 8, 9])], { type: "image/png" }),
}));

vi.mock("./pose/skeleton", () => ({
  createPoseViewport: (
    _canvas: HTMLCanvasElement,
    initialPose: PoseDocument,
  ) => {
    createViewportSpy();
    lastDoc = initialPose;
    let currentModelId = initialPose.actors[0]?.model_3d_id;
    let currentRig = initialPose.actors[0]?.rig ?? "mannequin";
    return {
      rig: { root: new THREE.Group() },
      scene: new THREE.Scene(),
      camera: new THREE.PerspectiveCamera(),
      applyPose: (doc: PoseDocument) => {
        lastDoc = doc;
      },
      setCamera: (cam: PoseCamera) => {
        setCameraSpy(cam);
        if (lastDoc !== null) {
          lastDoc = { ...lastDoc, camera: cam };
        }
      },
      readPose: () => ({
        version: 1 as const,
        camera: lastDoc?.camera ?? initialPose.camera,
        actors: [
          {
            id: "actor-1",
            rig: currentRig,
            ...(currentModelId !== undefined
              ? { model_3d_id: currentModelId }
              : {}),
            root: {
              position: [0, 0, 0] as [number, number, number],
              rotation: [0, 0, 0, 1] as [number, number, number, number],
            },
            bones: {},
          },
        ],
      }),
      selectBone: () => {},
      setMode: () => {},
      setCustomModel: async (
        url: string,
        format: "glb" | "fbx" | "vrm",
        modelId?: number,
      ) => {
        currentModelId = modelId;
        currentRig = format === "vrm" ? "vrm" : "custom";
        await setCustomModelSpy(url, format, modelId);
      },
      clearCustomModel: () => {
        currentModelId = undefined;
        currentRig = "mannequin";
        clearCustomModelSpy();
      },
      getCustomRoot: () =>
        currentModelId !== undefined ? fakeCustomRoot : null,
      updateBeforeRender: () => {
        updateBeforeRenderSpy();
      },
      resize: () => {},
      dispose: () => {},
    };
  },
}));

vi.mock("./pose/renderMaps", () => ({
  renderPoseMaps: (
    rig: unknown,
    camera: unknown,
    width: number,
    height: number,
    options: {
      customRoot?: THREE.Object3D | null;
      beforeRender?: () => void;
    },
  ) => renderPoseMapsSpy(rig, camera, width, height, options),
}));

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

describe("PoseEditor custom 3D model race, persistence, and camera distance", () => {
  let savedPayloads: Record<string, unknown>[];

  beforeEach(() => {
    savedPayloads = [];
    createViewportSpy.mockClear();
    setCustomModelSpy.mockClear();
    clearCustomModelSpy.mockClear();
    setCameraSpy.mockClear();
    updateBeforeRenderSpy.mockClear();
    renderPoseMapsSpy.mockClear();

    let nextImgId = 200;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        const method = init?.method ?? "GET";
        if (url === "/api/models-3d" && method === "GET") {
          return jsonResponse({
            models: [
              {
                id: 9,
                name: "Moca Avatar",
                reading: "",
                character_id: null,
                source_picture: null,
                source_turnaround: null,
                mesh_backend: "import",
                rig_backend: "none",
                format: "vrm",
                rigged: true,
                has_raw: false,
                state: "ready",
                error: null,
                created: 1,
                updated: 1,
              },
            ],
          });
        }
        if (url === "/api/control-images" && method === "POST") {
          const id = nextImgId++;
          return jsonResponse({ id, width: 832, height: 1216 }, 201);
        }
        if (url === "/api/poses" && method === "POST") {
          const payload = JSON.parse(String(init?.body ?? "{}")) as Record<
            string,
            unknown
          >;
          savedPayloads.push(payload);
          return jsonResponse(
            {
              id: 55,
              name: payload.name,
              reading: payload.reading ?? "",
              pose_json: payload.pose_json,
              tags: payload.tags ?? "",
              openpose_image: payload.openpose_image,
              depth_image: payload.depth_image,
              normal_image: payload.normal_image,
              preview_image: payload.preview_image,
              created: 1,
              updated: 1,
            },
            201,
          );
        }
        return jsonResponse({});
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("loads initialModelId without onMount race, exports customRoot maps, and preserves model_3d_id on save", async () => {
    const onsaved = vi.fn();
    render(PoseEditor, {
      initialModelId: 9,
      onsaved,
      oncancel: () => {},
    });

    await waitFor(() => {
      expect(setCustomModelSpy).toHaveBeenCalledWith(
        "/api/models-3d/9/file",
        "vrm",
        9,
      );
    });

    const nameInput = screen.getByLabelText("ポーズ名") as HTMLInputElement;
    await fireEvent.input(nameInput, { target: { value: "VRM 立ち" } });
    await fireEvent.click(screen.getByRole("button", { name: "保存" }));

    await waitFor(() => {
      expect(onsaved).toHaveBeenCalledTimes(1);
    });
    expect(renderPoseMapsSpy).toHaveBeenCalledTimes(1);
    const renderOpts = renderPoseMapsSpy.mock.calls[0]?.[4];
    expect(renderOpts?.customRoot).toBe(fakeCustomRoot);
    renderOpts?.beforeRender?.();
    expect(updateBeforeRenderSpy).toHaveBeenCalledTimes(1);

    const saved = savedPayloads[0];
    const doc = saved.pose_json as PoseDocument;
    expect(doc.actors[0].model_3d_id).toBe(9);
    expect(doc.actors[0].rig).toBe("vrm");
  });

  it("adjusts camera distance slider radially without warping a rear camera to +Z", async () => {
    render(PoseEditor, {
      initial: {
        id: 1,
        name: "背面",
        reading: "",
        pose_json: {
          version: 1,
          camera: {
            position: [0, 1.15, -2.8],
            target: [0, 0.95, 0],
            fov: 40,
          },
          actors: [
            {
              id: "actor-1",
              rig: "mannequin",
              root: { position: [0, 0, 0], rotation: [0, 0, 0, 1] },
              bones: {},
            },
          ],
        },
        tags: "",
        openpose_image: null,
        depth_image: null,
        normal_image: null,
        preview_image: null,
        created: 1,
        updated: 1,
      },
      oncancel: () => {},
    });

    await waitFor(() => {
      expect(createViewportSpy).toHaveBeenCalledTimes(1);
    });

    const distSlider = screen.getByLabelText(/距離/) as HTMLInputElement;
    await fireEvent.input(distSlider, { target: { value: "4.0" } });

    await waitFor(() => {
      expect(setCameraSpy).toHaveBeenCalled();
    });
    const lastCam =
      setCameraSpy.mock.calls[setCameraSpy.mock.calls.length - 1][0];
    expect(lastCam.position[2]).toBeLessThan(-3.5);
  });
});
