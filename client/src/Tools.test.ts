// @vitest-environment jsdom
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
import { dictionary } from "./lib/dictionary.svelte";
import { form } from "./lib/draft.svelte";
import { edit } from "./lib/edit.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { holding } from "./lib/holding.svelte";
import { loras } from "./lib/loras.svelte";
import { go } from "./lib/router.svelte";
import { selection } from "./lib/selection.svelte";
import { working } from "./lib/working.svelte";
import { handOn } from "./viewing";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(feed.state).toBe("ready"));
}

function shelfCell(id: number): HTMLElement {
  return document.querySelector<HTMLElement>(
    `.shelf-screen [data-cell][data-id="${id}"]`,
  )!;
}

async function toShelf() {
  go("shelf");
  await screen.findByRole("heading", { name: "棚" });
}

/** The viewer of picture `id` of the shelf screen, opened. */
async function viewing(id: number): Promise<HTMLElement> {
  await fireEvent.click(shelfCell(id));
  return screen.findByRole("dialog", { name: /\d+\/\d+$/ });
}

describe("the tools and the holds of the queue", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    edit.draft = { model: null, inputs: [], prompt: "", count: 2, seed: null };
    selection.stop();
    working.told = null;
    holding.failed = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("make a picture twice as large from its viewer, which waits on the shelf named by what was done", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    await toShelf();
    const viewer = await viewing(a.id);
    await handOn(viewer, "2倍化");
    expect(desk.sent.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/upscales",
      body: { picture: a.id, tool: "sample-sr" },
    });
    expect(
      await within(viewer).findByText(
        "2倍化を頼みました（1枚）。できた絵は棚に並びます",
      ),
    ).toBeTruthy();
    const made = desk.finals[0];
    await waitFor(() => expect(shelfCell(made.id)).toBeTruthy());
    expect(shelfCell(made.id).getAttribute("aria-label")).toBe(
      `2倍 ${made.id} 待機中`,
    );
    expect(shelfCell(made.id).textContent).toContain("2倍");
  });

  it("keep a tool that cannot be run in its place, with why, and tell the desk's refusal as it is", async () => {
    const desk = new FakeDesk();
    desk.tools[1] = {
      ...desk.tools[1],
      available: false,
      nodes: false,
      missing: ["ben3/sample.pth"],
    };
    const big = desk.shelved("gacha", { width: 5000, height: 5000 });
    await opened(desk);
    await toShelf();
    const viewer = await viewing(big.id);
    const button = within(viewer).getByRole("button", { name: "使う" });
    await fireEvent.click(button);
    const cutout = within(viewer).getByRole("button", {
      name: /^背景を切り抜く/,
    });
    expect(cutout.getAttribute("aria-disabled")).toBe("true");
    expect(cutout.textContent).toContain(
      "ComfyUIにノードがありません。ファイルが足りません: ben3/sample.pth",
    );
    await fireEvent.click(cutout);
    expect(desk.sent.some((one) => one.path === "/api/cutouts")).toBe(false);
    expect(button.getAttribute("aria-expanded"), "it stays open").toBe("true");

    // too large to be made twice as large: the desk's reason as it is
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "2倍化" }),
    );
    expect((await within(viewer).findByRole("alert")).textContent?.trim()).toBe(
      "頼めませんでした: picture: it is 5000x5000, which the upscale makes 10000x10000, larger than a picture of the shelf: 8192 a side and 40000000 pixels at most",
    );
  });

  it("cut out the pictures chosen on the shelf, one asked for each, and the choosing is over", async () => {
    const desk = new FakeDesk();
    const [a, b] = [desk.shelved("gacha"), desk.shelved("import")];
    await opened(desk);
    await toShelf();
    await fireEvent.click(screen.getByRole("button", { name: "選ぶ" }));
    await fireEvent.click(shelfCell(b.id));
    await fireEvent.click(shelfCell(a.id));
    await handOn(
      screen.getByRole("group", { name: "選んだ絵" }),
      "背景を切り抜く",
    );
    await waitFor(() =>
      expect(
        desk.sent
          .filter((one) => one.path === "/api/cutouts")
          .map((one) => (one.body as { picture: number }).picture),
      ).toEqual([b.id, a.id]),
    );
    expect(
      await screen.findByText(
        "背景の切り抜きを頼みました（2枚）。できた絵は棚に並びます",
      ),
    ).toBeTruthy();
    await waitFor(() => expect(selection.on).toBe(false));
  });

  it("leave the keys on the pictures beside one cancelled in its viewer, not on deleting it", async () => {
    const desk = new FakeDesk();
    desk.shelved("gacha");
    const waiting = desk.shelved("edit", { state: "waiting" });
    await opened(desk);
    await toShelf();
    await fireEvent.click(shelfCell(waiting.id));
    const viewer = await screen.findByRole("dialog", { name: /^加工/ });
    expect(
      viewer.getAttribute("aria-label"),
      "named as its cell is, with the model it is made with",
    ).toMatch(/^加工・Many Edit \d+\/\d+$/);
    const cancel = within(viewer).getByRole("button", { name: "取り消す" });
    cancel.focus();
    await fireEvent.click(cancel);
    await waitFor(() =>
      expect(desk.finals.find((one) => one.id === waiting.id)?.state).toBe(
        "cancelled",
      ),
    );
    await waitFor(() =>
      expect(["次の絵", "前の絵"]).toContain(
        document.activeElement?.getAttribute("aria-label"),
      ),
    );
    expect(viewer.contains(document.activeElement)).toBe(true);
  });

  it("tell what a tool made a picture of, by which tool, and lead to the picture it was made from", async () => {
    const desk = new FakeDesk();
    const source = desk.shelved("gacha");
    desk.shelved("edit", {
      width: 2048,
      height: 1536,
      recipe: {
        model: "sample-cut",
        family: null,
        positive: "",
        negative: "",
        settings: {
          width: 2048,
          height: 1536,
          steps: 0,
          cfg: 0,
          sampler: "",
          scheduler: "",
        },
        gacha: null,
        inputs: [source.id],
        tool: "cutout",
      },
    });
    const made = desk.finals[0];
    await opened(desk);
    await toShelf();
    const viewer = await viewing(made.id);
    expect(viewer.getAttribute("aria-label")).toMatch(/^切り抜き /);
    const recipe = viewer.querySelector(".recipe")!;
    expect(recipe.textContent?.replace(/\s+/g, " ")).toContain(
      "作業 背景の切り抜き 道具 Sample Cut 元の絵",
    );
    expect(recipe.textContent).toContain("2048×1536");
    expect(recipe.textContent).not.toMatch(/step|CFG|seed|指示/);
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "元の絵を開く" }),
    );
    await waitFor(() =>
      expect(
        screen
          .getByRole("dialog", { name: /^描画/ })
          .getAttribute("aria-label"),
      ).toBe("描画 2/2"),
    );
  });

  it("show a picture over a check that tells where it is transparent, on the shelf, in the viewer and in the edit", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    await opened(desk);
    await toShelf();
    expect(shelfCell(a.id).querySelector("img")?.classList).toContain(
      "checker",
    );
    const viewer = await viewing(a.id);
    expect(viewer.querySelector(".frame img")?.classList).toContain("checker");
    await fireEvent.keyDown(viewer, { key: "Escape" });
    edit.add(a.id);
    go("edit");
    await screen.findByRole("form", { name: "加工" });
    await waitFor(() =>
      expect(document.querySelector("[data-input] img")?.classList).toContain(
        "checker",
      ),
    );
  });

  it("tell who holds the queue, why and until when, lifted from the desk, and held from the settings", async () => {
    const desk = new FakeDesk();
    const soon = Math.floor(Date.now() / 1000) + 30 * 60;
    desk.holds = [
      {
        by: "renderer",
        reason: "batch render",
        since_unix: 1,
        until_unix: soon,
      },
    ];
    await opened(desk);
    const notice = await screen.findByText(/待機列を止めています/);
    // told in the band at the top too, wherever the page is and however narrow
    expect(screen.getByRole("banner").textContent).toContain("待機列を停止中");
    const held = notice.closest<HTMLElement>("[data-held]")!;
    expect(held.textContent).toContain("renderer");
    expect(held.textContent).toContain("batch render");
    expect(held.textContent).toMatch(/\d+:\d\dまで（あと(29|30)分）/);
    // told on the screen of the templates and the flows as well
    go("templates");
    await screen.findByRole("heading", { name: "型と流れ" });
    expect(screen.getByText(/待機列を止めています/)).toBeTruthy();
    // the band leads to where it is lifted
    await fireEvent.click(
      within(screen.getByRole("banner")).getByRole("button", {
        name: "待機列を停止中",
      }),
    );
    await screen.findByRole("heading", { name: "待機列" });
    expect(window.location.pathname).toBe("/settings");
    go("gacha");
    const again = (
      await screen.findByText(/待機列を止めています/)
    ).closest<HTMLElement>("[data-held]")!;
    await fireEvent.click(
      within(again).getByRole("button", { name: "「renderer」の停止を解除" }),
    );
    await waitFor(() =>
      expect(screen.queryByText(/待機列を止めています/)).toBeNull(),
    );
    expect(screen.getByRole("banner").textContent).not.toContain("停止中");
    expect(desk.sent.at(-1)).toMatchObject({
      method: "DELETE",
      path: "/api/hold",
    });

    // held from the settings, for a while, with why
    go("settings");
    const section = (
      await screen.findByRole("heading", { name: "待機列" })
    ).closest("section")!;
    await fireEvent.click(
      within(section).getByRole("button", { name: "止める" }),
    );
    expect(within(section).getByText("理由を書いてください")).toBeTruthy();
    await fireEvent.input(within(section).getByLabelText("止める理由"), {
      target: { value: "model update" },
    });
    await fireEvent.change(within(section).getByLabelText("長さ"), {
      target: { value: "60" },
    });
    await fireEvent.click(
      within(section).getByRole("button", { name: "止める" }),
    );
    await waitFor(() =>
      expect(desk.sent.at(-1)).toMatchObject({
        method: "PUT",
        path: "/api/hold",
        body: { by: "image-desk の画面", reason: "model update", minutes: 60 },
      }),
    );
    expect(
      await within(section).findByText(/model update・\d+:\d\dまで/),
    ).toBeTruthy();
    // the keys on the hold made, to lift it
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(section).getByRole("button", {
          name: "「image-desk の画面」の停止を解除",
        }),
      ),
    );
    expect(
      within(section).getByRole("button", { name: "止め直す" }),
    ).toBeTruthy();
    // until it is lifted; the reason written is let go once the queue is held
    await waitFor(() =>
      expect(
        (within(section).getByLabelText("止める理由") as HTMLInputElement)
          .value,
      ).toBe(""),
    );
    await fireEvent.input(within(section).getByLabelText("止める理由"), {
      target: { value: "maintenance" },
    });
    await fireEvent.change(within(section).getByLabelText("長さ"), {
      target: { value: "" },
    });
    await fireEvent.click(
      within(section).getByRole("button", { name: "止め直す" }),
    );
    await waitFor(() =>
      expect(section.querySelector(".holds")?.textContent).toContain(
        "maintenance・解除するまで",
      ),
    );
    await fireEvent.click(
      within(section).getByRole("button", {
        name: "「image-desk の画面」の停止を解除",
      }),
    );
    await waitFor(() => expect(desk.holds).toEqual([]));
    // its button gone, the keys on holding it again
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(section).getByLabelText("止める理由"),
      ),
    );
  });
});
