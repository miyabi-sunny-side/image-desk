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
import { showTab, toScreen } from "./shell";

/** The pictures the canvases were given, as the mask is made of one. */
let drawn: ImageData[] = [];

beforeEach(() => {
  drawn = [];
  // a canvas in the test DOM draws nothing: a stand-in keeps what the mask is made of
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
    () =>
      ({
        createImageData: (width: number, height: number) => ({
          width,
          height,
          data: new Uint8ClampedArray(width * height * 4),
        }),
        putImageData: (image: ImageData) => drawn.push(image),
        clearRect: () => undefined,
        beginPath: () => undefined,
        moveTo: () => undefined,
        lineTo: () => undefined,
        stroke: () => undefined,
      }) as unknown as CanvasRenderingContext2D,
  );
  vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue(
    "data:image/png;base64,AAAA",
  );
  // the surface is shown at the picture's own size
  vi.spyOn(
    HTMLCanvasElement.prototype,
    "getBoundingClientRect",
  ).mockReturnValue({
    left: 0,
    top: 0,
    width: 1024,
    height: 768,
    right: 1024,
    bottom: 768,
  } as DOMRect);
});

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
  await screen.findByRole("combobox", { name: "モデル" });
  // the finished pictures, which these are about
  await showTab("最近の棚");
}

function cell(id: number): HTMLElement {
  return document.querySelector<HTMLElement>(
    `[data-region=finals] [data-cell][data-id="${id}"]`,
  )!;
}

async function painting(desk: FakeDesk, id: number) {
  await waitFor(() => expect(cell(id)).toBeTruthy());
  await fireEvent.click(cell(id));
  await handOn(
    await screen.findByRole("dialog", { name: /^描画/ }),
    "一部を描き直す",
  );
  return screen.findByRole("dialog", { name: "一部を描き直す" });
}

/** A hand from `from` to `to`, pressed, moved and let go. */
async function hand(
  surface: HTMLElement,
  from: [number, number],
  to: [number, number],
) {
  await fireEvent.pointerDown(surface, {
    clientX: from[0],
    clientY: from[1],
    pointerId: 1,
    button: 0,
    pointerType: "mouse",
  });
  await fireEvent.pointerMove(surface, {
    clientX: to[0],
    clientY: to[1],
    pointerId: 1,
  });
  await fireEvent.pointerUp(surface, { pointerId: 1 });
}

describe("a part drawn again", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    edit.reset();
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

  it("asks with a mask of the picture's size, its edges blurred inward, and tells when nothing is painted", async () => {
    const desk = new FakeDesk();
    const picture = desk.shelved("gacha");
    await opened(desk);
    const dialog = await painting(desk, picture.id);
    expect(
      screen.queryByRole("dialog", { name: /描画/ }),
      "the viewer closes",
    ).toBeNull();
    const surface = within(dialog).getByLabelText("塗る面");
    await waitFor(() =>
      expect(document.activeElement, "the keys begin on the surface").toBe(
        surface,
      ),
    );
    const ask = within(dialog).getByRole("button", {
      name: "描き直す",
    }) as HTMLButtonElement;
    // what is missing is told by the button, which waits for it
    const why = () => within(dialog).getByRole("status").textContent?.trim();
    expect(ask.disabled).toBe(true);
    expect(why()).toBe("塗った所がありません。描き直す所を塗ってください");

    await hand(surface, [100, 100], [400, 100]);
    expect(ask.disabled).toBe(true);
    expect(why()).toBe("描くものを入力してください");
    await fireEvent.input(within(dialog).getByLabelText("描くもの"), {
      target: { value: "a blue bucket" },
    });
    expect(ask.disabled).toBe(false);
    expect(within(dialog).queryByRole("status")).toBeNull();
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "描き直す" }),
    );
    await waitFor(() =>
      expect(desk.sent.some((one) => one.path === "/api/inpaints")).toBe(true),
    );
    const asked = desk.sent.find((one) => one.path === "/api/inpaints")
      ?.body as Record<string, unknown>;
    expect(asked).toMatchObject({
      picture: picture.id,
      mask: "data:image/png;base64,AAAA",
      model: "tall-xl",
      positive: "a blue bucket",
      strength: 0.75,
      count: 2,
    });
    const mask = drawn.at(-1)!;
    expect([mask.width, mask.height], "the picture's own size").toEqual([
      1024, 768,
    ]);
    const at = (x: number, y: number) => mask.data[(y * 1024 + x) * 4];
    expect(at(250, 100), "within what is painted").toBe(255);
    expect(at(700, 600), "outside it").toBe(0);
    // the brush reaches 23px (3% of the shorter side): its edge blurred inward
    expect(at(250, 100 + 20)).toBeGreaterThan(0);
    expect(at(250, 100 + 20)).toBeLessThan(255);
    expect(at(250, 100 + 30), "nothing past what is painted").toBe(0);
    expect(await within(dialog).findByText(/頼みました（2枚）/)).toBeTruthy();
  });

  it("undoes and does again a hand at a time, clears all, and takes the keys of the brush", async () => {
    const desk = new FakeDesk();
    const picture = desk.shelved("gacha");
    await opened(desk);
    const dialog = await painting(desk, picture.id);
    const surface = within(dialog).getByLabelText("塗る面");
    const undo = within(dialog).getByRole("button", {
      name: "元に戻す",
    }) as HTMLButtonElement;
    const redo = within(dialog).getByRole("button", {
      name: "やり直す",
    }) as HTMLButtonElement;
    expect(undo.disabled).toBe(true);
    await hand(surface, [100, 100], [200, 100]);
    await hand(surface, [100, 300], [200, 300]);
    expect(undo.disabled).toBe(false);
    await fireEvent.keyDown(surface, { key: "z", ctrlKey: true });
    expect(redo.disabled, "one hand undone").toBe(false);
    await fireEvent.keyDown(surface, {
      key: "z",
      ctrlKey: true,
      shiftKey: true,
    });
    expect(redo.disabled, "and done again").toBe(true);
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "全部消す" }),
    );
    await fireEvent.input(within(dialog).getByLabelText("描くもの"), {
      target: { value: "a blue bucket" },
    });
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "描き直す" }),
    );
    expect(
      await within(dialog).findByText(/塗った所がありません/),
    ).toBeTruthy();
    // and the clearing is undone as a hand is
    await fireEvent.click(undo);
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "描き直す" }),
    );
    await waitFor(() =>
      expect(desk.sent.some((one) => one.path === "/api/inpaints")).toBe(true),
    );

    const width = () => within(dialog).getByText(/^筆の太さ/).textContent;
    const before = width();
    await fireEvent.keyDown(surface, { key: "]" });
    expect(width()).not.toBe(before);
    // the slider tells the width it shows
    const slider = within(dialog).getByRole("slider", { name: /筆の太さ/ });
    expect(width()).toContain(slider.getAttribute("aria-valuetext"));
    // the keys work wherever they are in the dialog, but in what is typed into
    const eraser = within(dialog).getByRole("button", { name: "消しゴム" });
    const closing = within(dialog).getAllByRole("button", {
      name: "閉じる",
    })[0];
    closing.focus();
    await fireEvent.keyDown(closing, { key: "e" });
    expect(eraser.getAttribute("aria-pressed")).toBe("true");
    await fireEvent.keyDown(within(dialog).getByLabelText("描くもの"), {
      key: "e",
    });
    expect(eraser.getAttribute("aria-pressed"), "typed, not switched").toBe(
      "true",
    );
    await fireEvent.keyDown(slider, { key: "v" });
    expect(
      within(dialog)
        .getByRole("button", { name: "塗りを隠す" })
        .getAttribute("aria-pressed"),
    ).toBe("true");
  });

  it("opens from the edits too, and keeps its place, telling what to bring, where ComfyUI lacks the nodes", async () => {
    const desk = new FakeDesk();
    desk.inpaint = false;
    const picture = desk.shelved("gacha");
    await opened(desk);
    await toScreen("加工");
    await screen.findByRole("form", { name: "加工" });
    edit.draft.inputs = [picture.id];
    const opener = await screen.findByRole("button", {
      name: "一部を描き直す",
    });
    opener.focus();
    await fireEvent.click(opener);
    const dialog = await screen.findByRole("dialog", {
      name: "一部を描き直す",
    });
    expect(within(dialog).getByRole("status").textContent).toContain(
      "ComfyUI-Inpaint-CropAndStitch",
    );
    expect(
      (
        within(dialog).getByRole("button", {
          name: "描き直す",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(dialog).getByLabelText("塗る面"),
      ),
    );
    // closed, the keys go back to where it was opened from
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });

  it("goes back to the cell of the shelf it was opened from, through the viewer", async () => {
    const desk = new FakeDesk();
    const picture = desk.shelved("gacha");
    await opened(desk);
    const dialog = await painting(desk, picture.id);
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(dialog).getByLabelText("塗る面"),
      ),
    );
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(cell(picture.id)));
  });

  it("shows the picture a result was drawn from in the result's place, to compare", async () => {
    const desk = new FakeDesk();
    const source = desk.shelved("gacha");
    const result = desk.shelved("edit", {
      recipe: {
        model: "tall-xl",
        family: "sdxl",
        positive: "a blue bucket",
        negative: "",
        settings: {
          width: 1024,
          height: 768,
          steps: 20,
          cfg: 5,
          sampler: "euler",
          scheduler: "normal",
        },
        gacha: null,
        inputs: [source.id],
        strength: 0.75,
      },
    });
    await opened(desk);
    await waitFor(() => expect(cell(result.id)).toBeTruthy());
    await fireEvent.click(cell(result.id));
    const toggle = await screen.findByRole("button", { name: "元の絵" });
    const shown = () =>
      document.querySelector<HTMLImageElement>("[data-viewer=final] img")!;
    expect(shown().getAttribute("src")).toBe(
      `/api/finals/${result.id}/picture`,
    );
    await fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    expect(shown().getAttribute("src")).toBe(
      `/api/finals/${source.id}/picture`,
    );
    expect(shown().alt).toBe("描き直す前の絵");
  });

  it("uses GuidedRange for inpaint strength with presets inside the recommended range", async () => {
    const desk = new FakeDesk();
    const picture = desk.shelved("gacha");
    await opened(desk);
    const dialog = await painting(desk, picture.id);

    const slider = within(dialog).getByLabelText(
      "描き直しの強さ",
    ) as HTMLInputElement;
    expect(slider.type).toBe("range");
    expect(slider.value).toBe("0.75");
    expect(within(dialog).getByText("推奨: 0.45〜0.85")).toBeTruthy();

    for (const label of ["弱め", "標準", "強め"]) {
      await fireEvent.click(
        within(dialog).getByRole("button", { name: label }),
      );
      expect(dialog.querySelector('[data-warn="true"]')).toBeNull();
    }
  });

  it("launches from /edit 部分修正 mode and sends negative prompt to POST /api/inpaints", async () => {
    const desk = new FakeDesk();
    const picture = desk.shelved("gacha");
    await opened(desk);
    await toScreen("加工");
    const editForm = await screen.findByRole("form", { name: "加工" });

    await fireEvent.click(
      within(editForm).getByRole("button", { name: "部分修正" }),
    );
    edit.relay(picture.id);
    const launchBtn = within(editForm).getByRole("button", {
      name: "マスクを塗って描き直す",
    }) as HTMLButtonElement;
    await waitFor(() => expect(launchBtn.disabled).toBe(false));
    await fireEvent.click(launchBtn);

    const dialog = await screen.findByRole("dialog", {
      name: "一部を描き直す",
    });
    const surface = within(dialog).getByLabelText("塗る面");
    await hand(surface, [100, 100], [200, 100]);
    await fireEvent.input(within(dialog).getByLabelText("描くもの"), {
      target: { value: "sunglasses" },
    });
    await fireEvent.input(within(dialog).getByLabelText("ネガティブ"), {
      target: { value: "blurry, artifacts" },
    });
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "描き直す" }),
    );

    await waitFor(() =>
      expect(
        desk.sent.find((one) => one.path === "/api/inpaints")?.body,
      ).toMatchObject({
        picture: picture.id,
        positive: "sunglasses",
        negative: "blurry, artifacts",
      }),
    );
  });
});
