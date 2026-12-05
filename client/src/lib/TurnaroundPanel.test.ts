import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Final, Tool, Turnaround } from "./api";
import { finalChoices } from "./imageActions";
import { loadModels } from "./models.svelte";
import { poseExtract } from "./poseExtract.svelte";
import PosesScreen from "./PosesScreen.svelte";
import { toolUnavailableReason } from "./tools";
import TurnaroundPanel from "./TurnaroundPanel.svelte";

const TOOLS_MISSING: Tool[] = [
  {
    id: "sam3d",
    kind: "sam-3d-body",
    does: "pose_extract",
    name: "SAM 3D Body",
    available: false,
    missing: ["sam3d_body/sam3d-body.safetensors"],
    nodes: false,
  },
  {
    id: "ta",
    kind: "minimini-h3-turnaround",
    does: "turnaround",
    name: "MiniMini-H3 360",
    available: false,
    missing: [],
    nodes: false,
  },
  {
    id: "vggt",
    kind: "vggt-geometry",
    does: "vggt",
    name: "VGGT",
    available: false,
    missing: [],
    nodes: false,
  },
];

const TOOLS_READY: Tool[] = TOOLS_MISSING.map((t) => ({
  ...t,
  available: true,
  missing: [],
  nodes: true,
}));

function sampleTurnaround(overrides: Partial<Turnaround> = {}): Turnaround {
  return {
    id: 7,
    source_picture: 12,
    state: "done",
    video_file: null,
    frames: ["frames/000.png", "frames/001.png", "frames/002.png"],
    frame_count: 12,
    cutout: false,
    run_vggt: true,
    vggt_state: "idle",
    vggt_cameras_file: null,
    vggt_pointcloud_file: null,
    error: null,
    created: 100,
    updated: 200,
    ...overrides,
  };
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
        return new Response(JSON.stringify({}), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      }
      return matched(init);
    });
}

describe("SAM 3D Body & MiniMini-H3 + VGGT UI", () => {
  afterEach(() => {
    cleanup();
    poseExtract.reset();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("disables pose extraction and turnaround menu items with reason when uninstalled", () => {
    expect(toolUnavailableReason(TOOLS_MISSING, "sam-3d-body")).toBe(
      "必要なモデル・ノードを導入してください",
    );
    expect(toolUnavailableReason(TOOLS_READY, "sam-3d-body")).toBeNull();

    const final: Final = {
      id: 10,
      gacha: 1,
      candidate: 2,
      seed: 1,
      state: "done",
      error: null,
      created: 1,
      started: 1,
      finished: 2,
      small: "/api/finals/10/small",
      picture: "/api/finals/10/picture",
      recipe: null,
    };
    const noop = () => {};
    const missingChoices = finalChoices(
      final,
      "shelf",
      { tools: TOOLS_MISSING, sending: false, inpaint: false },
      {
        open: noop,
        relay: noop,
        inpaint: noop,
        album: noop,
        label: noop,
        bundle: noop,
        tool: noop,
        extractPose: noop,
        turnaround: noop,
        apply: noop,
        save: noop,
        cancel: noop,
        remove: noop,
      },
    );
    const extractItem = missingChoices.find(
      (c) => c.mark === "data-extract-pose",
    );
    const taItem = missingChoices.find((c) => c.mark === "data-turnaround");
    expect(extractItem?.why).toBe("必要なモデル・ノードを導入してください");
    expect(taItem?.why).toBe("必要なモデル・ノードを導入してください");
  });

  it("renders turnaround frames, disables VGGT when missing, and triggers VGGT/delete when ready", async () => {
    const jsonResp = (data: unknown) =>
      new Response(JSON.stringify(data), {
        status: 200,
        headers: { "content-type": "application/json" },
      });

    // Load missing tools into shared models store
    mockFetch({
      "GET /api/models": () =>
        jsonResp({
          comfyui_error: null,
          inpaint: false,
          models: [],
          tools: TOOLS_MISSING,
          controlnets: [],
        }),
      "GET /api/turnarounds": () =>
        jsonResp({
          turnarounds: [sampleTurnaround({ video_file: "turnaround.mp4" })],
        }),
    });
    await loadModels();

    render(TurnaroundPanel);
    await waitFor(() => {
      expect(screen.getByText(/ターンアラウンド #7/)).toBeTruthy();
    });
    expect(screen.getAllByAltText(/フレーム /)).toHaveLength(3);
    const video = document.querySelector<HTMLVideoElement>("video.ta-video");
    expect(video?.getAttribute("src")).toBe("/api/turnarounds/7/video");
    const saveLink = screen.getByText("MP4 を保存");
    expect(saveLink.classList.contains("btn")).toBe(true);
    expect(saveLink.classList.contains("compact")).toBe(true);
    expect(saveLink.classList.contains("small")).toBe(false);
    const vggtBtn =
      document.querySelector<HTMLButtonElement>("[data-run-vggt]");
    expect(vggtBtn?.disabled).toBe(true);
    expect(
      screen.getByText("必要なモデル・ノードを導入してください"),
    ).toBeTruthy();

    cleanup();
    vi.restoreAllMocks();

    // Now with VGGT ready: run VGGT and delete
    let vggtCalled = false;
    let deleteCalled = false;
    mockFetch({
      "GET /api/models": () =>
        jsonResp({
          comfyui_error: null,
          inpaint: false,
          models: [],
          tools: TOOLS_READY,
          controlnets: [],
        }),
      "GET /api/turnarounds": () =>
        jsonResp({ turnarounds: [sampleTurnaround()] }),
      "POST /api/turnarounds/7/vggt": () => {
        vggtCalled = true;
        return jsonResp(sampleTurnaround({ vggt_state: "waiting" }));
      },
      "DELETE /api/turnarounds/7": () => {
        deleteCalled = true;
        return new Response(null, { status: 204 });
      },
    });
    await loadModels();

    render(TurnaroundPanel);
    await waitFor(() => {
      expect(screen.getByText(/ターンアラウンド #7/)).toBeTruthy();
    });
    const runBtn =
      document.querySelector<HTMLButtonElement>("[data-run-vggt]")!;
    expect(runBtn.disabled).toBe(false);
    await fireEvent.click(runBtn);
    await waitFor(() => {
      expect(vggtCalled).toBe(true);
      expect(screen.getByText("VGGT: 待機中")).toBeTruthy();
    });

    const delBtn = document.querySelector<HTMLButtonElement>(
      "[data-delete-turnaround]",
    )!;
    await fireEvent.click(delBtn);
    const confirmDialog = await screen.findByRole("dialog", {
      name: "ターンアラウンドを削除",
    });
    expect(deleteCalled).toBe(false);
    expect(document.activeElement?.textContent?.trim()).toBe("キャンセル");
    await fireEvent.click(screen.getByRole("button", { name: "削除する" }));
    await waitFor(() => {
      expect(deleteCalled).toBe(true);
    });
    expect(confirmDialog.isConnected).toBe(false);
  });

  it("starts SAM 3D Body extraction from PosesScreen shelf picker", async () => {
    const jsonResp = (data: unknown) =>
      new Response(JSON.stringify(data), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    let extractedPicture: number | null = null;
    mockFetch({
      "GET /api/models": () =>
        jsonResp({
          comfyui_error: null,
          inpaint: false,
          models: [],
          tools: TOOLS_READY,
          controlnets: [],
        }),
      "GET /api/poses": () => jsonResp({ poses: [] }),
      "GET /api/turnarounds": () => jsonResp({ turnarounds: [] }),
      "GET /api/finals": () =>
        jsonResp({
          finals: [
            {
              id: 55,
              gacha: 1,
              candidate: 1,
              seed: 1,
              state: "done",
              error: null,
              created: 1,
              started: 1,
              finished: 2,
              small: "/api/finals/55/small",
              picture: "/api/finals/55/picture",
              recipe: null,
            },
          ],
          total: 1,
        }),
      "POST /api/poses/extract": (init) => {
        const body = JSON.parse(String(init?.body ?? "{}")) as {
          picture: number;
        };
        extractedPicture = body.picture;
        return jsonResp({
          id: 9,
          source_picture: body.picture,
          name: "SAM 3D Pose #55",
          state: "waiting",
          pose_id: null,
          error: null,
          created: 1,
          updated: 1,
        });
      },
    });
    await loadModels();

    render(PosesScreen);
    const btn = document.querySelector<HTMLButtonElement>(
      "[data-extract-from-picture]",
    )!;
    expect(btn.disabled).toBe(false);
    await fireEvent.click(btn);
    await waitFor(() => {
      expect(screen.getByAltText("棚画像 #55")).toBeTruthy();
    });
    await fireEvent.click(screen.getByAltText("棚画像 #55"));
    await waitFor(() => {
      expect(extractedPicture).toBe(55);
      expect(screen.getByText(/3D ポーズ抽出を開始しました/)).toBeTruthy();
    });
  });

  it("auto-refreshes in-progress turnarounds via polling until done", async () => {
    vi.useFakeTimers();
    let polls = 0;
    const jsonResp = (data: unknown) =>
      new Response(JSON.stringify(data), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    mockFetch({
      "GET /api/turnarounds": () => {
        polls += 1;
        return jsonResp({
          turnarounds: [
            polls === 1
              ? sampleTurnaround({
                  id: 31,
                  state: "running",
                  frames: [],
                  vggt_state: "idle",
                })
              : sampleTurnaround({
                  id: 31,
                  state: "done",
                  frames: ["frames/000.png"],
                  vggt_state: "done",
                }),
          ],
        });
      },
    });

    render(TurnaroundPanel);
    await waitFor(() => {
      expect(screen.getByText("360度動画: 実行中")).toBeTruthy();
    });

    await vi.advanceTimersByTimeAsync(2100);
    await waitFor(() => {
      expect(screen.getByText("360度動画: 完了")).toBeTruthy();
      expect(screen.getByText("VGGT: 完了")).toBeTruthy();
    });
    const pollsWhenDone = polls;
    await vi.advanceTimersByTimeAsync(6000);
    expect(polls).toBe(pollsWhenDone);
  });

  it("polls fetchPoseExtraction to notify completion and refresh poses, and reports failures", async () => {
    vi.useFakeTimers();
    const jsonResp = (data: unknown) =>
      new Response(JSON.stringify(data), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    let extractionState: "running" | "done" | "failed" = "running";
    let extractionError: string | null = null;
    let currentPoses: unknown[] = [];

    mockFetch({
      "GET /api/models": () =>
        jsonResp({
          comfyui_error: null,
          inpaint: false,
          models: [],
          tools: TOOLS_READY,
          controlnets: [],
        }),
      "GET /api/poses/extract/9": () =>
        jsonResp({
          id: 9,
          source_picture: 55,
          name: "抽出ポーズA",
          state: extractionState,
          pose_id: extractionState === "done" ? 101 : null,
          error: extractionError,
          created: 1,
          updated: 2,
        }),
      "GET /api/poses/extract/10": () =>
        jsonResp({
          id: 10,
          source_picture: 55,
          name: "失敗ポーズB",
          state: "failed",
          pose_id: null,
          error: "no person detected",
          created: 1,
          updated: 2,
        }),
      "GET /api/poses": () => jsonResp({ poses: currentPoses }),
      "GET /api/turnarounds": () => jsonResp({ turnarounds: [] }),
    });
    await loadModels();

    render(PosesScreen);
    await waitFor(() => {
      expect(screen.getByText(/保存済みポーズはありません/)).toBeTruthy();
    });

    // Track an in-progress extraction -> transitions to done and refreshes pose list
    poseExtract.track({
      id: 9,
      source_picture: 55,
      name: "抽出ポーズA",
      state: "running",
      pose_id: null,
      error: null,
      created: 1,
      updated: 1,
    });
    extractionState = "done";
    currentPoses = [
      {
        id: 101,
        name: "抽出ポーズA",
        reading: "",
        pose_json: null,
        tags: "",
        openpose_image: null,
        depth_image: null,
        normal_image: null,
        preview_image: null,
        created: 1,
        updated: 2,
      },
    ];
    await vi.advanceTimersByTimeAsync(2100);
    await waitFor(() => {
      expect(
        screen.getByText("3D ポーズ「抽出ポーズA」の抽出が完了しました。"),
      ).toBeTruthy();
      expect(screen.getByText("抽出ポーズA")).toBeTruthy();
    });

    // Track a failing extraction -> notifies with role="alert"
    poseExtract.track({
      id: 10,
      source_picture: 55,
      name: "失敗ポーズB",
      state: "running",
      pose_id: null,
      error: null,
      created: 1,
      updated: 1,
    });
    await vi.advanceTimersByTimeAsync(2100);
    await waitFor(() => {
      const alert = screen.getByRole("alert");
      expect(alert.textContent).toContain("no person detected");
    });
  });
});
