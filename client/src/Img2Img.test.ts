import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import App from "./App.svelte";
import { FakeDesk } from "./fakeDesk";
import { handOn } from "./viewing";
import { dictionary } from "./lib/dictionary.svelte";
import { edit } from "./lib/edit.svelte";
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { loras } from "./lib/loras.svelte";
import { go } from "./lib/router.svelte";
import { showTab } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
  await screen.findByRole("combobox", { name: "モデル" });
  await showTab("最近の棚");
}

function cell(id: number): HTMLElement {
  return document.querySelector<HTMLElement>(
    `[data-region=finals] [data-cell][data-id="${id}"]`,
  )!;
}

describe("SDXL img2img", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    edit.draft = { model: null, inputs: [], prompt: "", count: 2, seed: null };
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    go("gacha");
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("opens from the viewer, prefills an SDXL source recipe, submits POST /api/img2img, and supports original comparison", async () => {
    const desk = new FakeDesk();
    const source = desk.shelved("gacha", {
      width: 1024,
      height: 1344,
      recipe: {
        model: "tall-xl",
        family: "sdxl",
        positive: "1girl, smile, seaside",
        negative: "lowres",
        settings: {
          width: 1024,
          height: 1344,
          steps: 28,
          cfg: 5,
          sampler: "euler",
          scheduler: "normal",
        },
        gacha: { cut: 0.25 },
      },
    });
    await opened(desk);
    await waitFor(() => expect(cell(source.id)).toBeTruthy());

    // Open viewer and choose "差分を作る (img2img)" from the menu.
    await fireEvent.click(cell(source.id));
    const viewer = await screen.findByRole("dialog", { name: /^描画/ });
    await handOn(viewer, "差分を作る (img2img)");

    const dialog = await screen.findByRole("dialog", {
      name: "差分を作る (img2img)",
    });
    expect(
      (within(dialog).getByLabelText("プロンプト") as HTMLTextAreaElement)
        .value,
    ).toBe("1girl, smile, seaside");
    expect(
      (within(dialog).getByLabelText("ネガティブ") as HTMLTextAreaElement)
        .value,
    ).toBe("lowres");
    expect(
      (within(dialog).getByLabelText("モデル") as HTMLSelectElement).value,
    ).toBe("tall-xl");

    // Pick preset "大幅変更" (0.75) and submit 1 variation.
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "大幅変更" }),
    );
    await fireEvent.input(within(dialog).getByLabelText("枚数"), {
      target: { value: "1" },
    });
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "差分を作る" }),
    );

    await waitFor(() =>
      expect(
        desk.sent.some(
          (one) => one.method === "POST" && one.path === "/api/img2img",
        ),
      ).toBe(true),
    );
    const posted = desk.sent.find(
      (one) => one.method === "POST" && one.path === "/api/img2img",
    );
    expect(posted?.body).toMatchObject({
      picture: source.id,
      model: "tall-xl",
      positive: "1girl, smile, seaside",
      negative: "lowres",
      denoise: 0.75,
      count: 1,
    });

    // Close dialog; the generated result appears on the shelf marked as "差分" and toggles with "元の絵".
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "キャンセル" }),
    );
    const created = desk.finals.find((one) => one.id !== source.id)!;
    await waitFor(() => expect(cell(created.id)).toBeTruthy());
    expect(cell(created.id).textContent).toContain("差分");

    await fireEvent.click(cell(created.id));
    const toggle = await screen.findByRole("button", { name: "元の絵" });
    const img = () =>
      document.querySelector<HTMLImageElement>("[data-viewer=final] img")!;
    expect(img().getAttribute("src")).toBe(`/api/finals/${created.id}/picture`);
    await fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    expect(img().getAttribute("src")).toBe(`/api/finals/${source.id}/picture`);
    expect(img().alt).toBe("元の絵");
    const viewerText =
      document.querySelector("[data-viewer=final]")?.textContent ?? "";
    expect(viewerText).toContain("差分 (img2img)");
    expect(viewerText).toContain("プロンプト");
    expect(viewerText).not.toContain("描き直し");
  });

  it("validates seed, uses novalidate, supports Ctrl+Enter submit, pose picker, and warns on empty ControlNet slot", async () => {
    const desk = new FakeDesk();
    desk.controlnets = [
      {
        id: "sdxl-union",
        family: "sdxl",
        name: "SDXL Union ProMax",
        kind: "union",
        types: ["openpose", "depth", "normal"],
        available: true,
        missing: [],
      },
    ];
    desk.poses = [
      {
        id: 10,
        name: "立ちポーズ",
        reading: "たちぽーず",
        pose_json: null,
        tags: "standing, full body",
        openpose_image: 31,
        depth_image: 32,
        normal_image: null,
        preview_image: 31,
        created: 1000,
        updated: 1000,
      },
    ];
    const source = desk.shelved("gacha", {
      width: 1024,
      height: 1344,
      recipe: {
        model: "tall-xl",
        family: "sdxl",
        positive: "1girl, park",
        negative: "blurry",
        settings: {
          width: 1024,
          height: 1344,
          steps: 28,
          cfg: 5,
          sampler: "euler",
          scheduler: "normal",
        },
        gacha: { cut: 0.25 },
      },
    });
    await opened(desk);
    await waitFor(() => expect(cell(source.id)).toBeTruthy());

    await fireEvent.click(cell(source.id));
    const viewer = await screen.findByRole("dialog", { name: /^描画/ });
    await handOn(viewer, "差分を作る (img2img)");

    const dialog = await screen.findByRole("dialog", {
      name: "差分を作る (img2img)",
    });
    const formEl = dialog.querySelector("form#img2img-form") as HTMLFormElement;
    expect(formEl.noValidate).toBe(true);

    // Invalid seed disables submit and sets aria-invalid.
    const seedInput = within(dialog).getByLabelText(
      /シード/,
    ) as HTMLInputElement;
    const submitBtn = within(dialog).getByRole("button", {
      name: "差分を作る",
    }) as HTMLButtonElement;
    for (const bad of ["abc", "-1", "1.5", "9007199254740991"]) {
      await fireEvent.input(seedInput, { target: { value: bad } });
      expect(seedInput.getAttribute("aria-invalid")).toBe("true");
      expect(submitBtn.disabled).toBe(true);
    }
    await fireEvent.input(seedInput, { target: { value: "4242" } });
    expect(seedInput.getAttribute("aria-invalid")).toBeNull();
    expect(submitBtn.disabled).toBe(false);

    // Adding an empty ControlNet slot blocks submit with explicit warning until removed or filled.
    await fireEvent.click(
      within(dialog).getByRole("button", { name: /スロットを追加/ }),
    );
    expect(submitBtn.disabled).toBe(true);
    expect(dialog.textContent).toContain("制御画像が未選択");

    // Pick a saved pose from ControlNetPanel -> replaces slots with OpenPose + Depth and links tags!
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "保存済みポーズから選ぶ" }),
    );
    const poseModal = await screen.findByRole("dialog", {
      name: "保存済みポーズから選ぶ",
    });
    await fireEvent.click(
      await within(poseModal).findByRole("button", { name: /立ちポーズ/ }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "保存済みポーズから選ぶ" }),
      ).toBeNull(),
    );
    expect(dialog.querySelector("[data-pose-tags]")?.textContent).toContain(
      "standing, full body",
    );
    expect(submitBtn.disabled).toBe(false);

    // Submit via Ctrl+Enter from the positive prompt textarea.
    const promptInput = within(dialog).getByLabelText("プロンプト");
    await fireEvent.keyDown(promptInput, { key: "Enter", ctrlKey: true });

    await waitFor(() =>
      expect(
        desk.sent.some(
          (one) => one.method === "POST" && one.path === "/api/img2img",
        ),
      ).toBe(true),
    );
    const posted = desk.sent.find(
      (one) => one.method === "POST" && one.path === "/api/img2img",
    );
    expect(posted?.body).toMatchObject({
      picture: source.id,
      model: "tall-xl",
      seed: 4242,
      pose_id: 10,
      apply_pose_tags: true,
      controlnets: [
        expect.objectContaining({
          controlnet: "sdxl-union",
          mode: "openpose",
          image_id: 31,
        }),
        expect.objectContaining({
          controlnet: "sdxl-union",
          mode: "depth",
          image_id: 32,
        }),
      ],
    });
  });
});
