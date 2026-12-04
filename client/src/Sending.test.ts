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
import { bundling } from "./lib/bundling.svelte";
import { dictionary } from "./lib/dictionary.svelte";
import { form } from "./lib/draft.svelte";
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { loras } from "./lib/loras.svelte";
import { panels } from "./lib/panels.svelte";
import { go } from "./lib/router.svelte";
import { selection } from "./lib/selection.svelte";
import { sending } from "./lib/sending.svelte";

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

/** Whatever the page shows or tells of itself names video-desk. */
function told(): boolean {
  return /video[- ]?desk/i.test(document.body.innerHTML);
}

/** What came of each picture handed on, in order. */
function results(): string[] {
  return [...document.querySelectorAll("[data-sent]")].map(
    (row) => row.textContent?.replace(/\s+/g, " ").trim() ?? "",
  );
}

function withLabels(desk: FakeDesk) {
  desk.videoDesk = true;
  desk.labels = [
    { id: "a1", name: "Sample Label" },
    { id: "b2", name: "Other Label" },
  ];
}

describe("handing pictures on to video-desk", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    selection.stop();
    bundling.told = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    panels.history = false;
    sending.asked = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("tells nothing of video-desk anywhere while it is not set", async () => {
    const desk = new FakeDesk();
    const a = desk.shelved("gacha");
    desk.character({ name: "Sample Robot" }, [a.id]);
    await opened(desk);
    expect(told(), "the gachas").toBe(false);

    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
    expect(told(), "the menu").toBe(false);
    await fireEvent.keyDown(window, { key: "Escape" });

    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    await fireEvent.click(screen.getByRole("button", { name: "選ぶ" }));
    await fireEvent.click(shelfCell(a.id));
    expect(told(), "the shelf, choosing").toBe(false);
    selection.stop();
    await fireEvent.click(shelfCell(a.id));
    await screen.findByRole("dialog", { name: /^本番/ });
    expect(told(), "the viewer").toBe(false);
    await fireEvent.keyDown(window, { key: "Escape" });

    go("characters");
    await screen.findByText("Sample Robot");
    expect(told(), "the characters").toBe(false);
    await fireEvent.click(
      screen.getByRole("button", { name: "「Sample Robot」を変える" }),
    );
    await screen.findByRole("dialog", { name: "キャラクターを変える" });
    expect(told(), "a character").toBe(false);
    expect(desk.sent.some((one) => one.path.includes("video-desk"))).toBe(
      false,
    );
  });

  it("hands a picture on from its viewer under a label of video-desk, and keeps the label chosen", async () => {
    const desk = new FakeDesk();
    withLabels(desk);
    const a = desk.shelved("gacha");
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    await fireEvent.click(shelfCell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    const opener = within(viewer).getByRole("button", {
      name: "video-desk へ送る",
    });
    opener.focus();
    await fireEvent.click(opener);
    const dialog = await screen.findByRole("dialog", {
      name: "video-desk へ送る",
    });
    expect(within(dialog).getByText("1枚を送ります")).toBeTruthy();
    const label = (await within(dialog).findByLabelText(
      "送り先のラベル",
    )) as HTMLSelectElement;
    expect(
      [...label.options].map((option) => option.textContent?.trim()),
      "the names as video-desk tells them",
    ).toEqual(["Sample Label", "Other Label"]);
    expect(label.value).toBe("a1");
    await waitFor(() => expect(document.activeElement).toBe(label));
    await fireEvent.change(label, { target: { value: "b2" } });
    await fireEvent.click(within(dialog).getByRole("button", { name: "送る" }));
    expect(await within(dialog).findByText("1枚が入りました")).toBeTruthy();
    expect(results()).toEqual(["1枚目: 入りました"]);
    expect(desk.sent.at(-1)).toMatchObject({
      path: "/api/video-desk/send",
      body: { label: "b2", pictures: [a.id] },
    });
    await fireEvent.click(
      within(dialog).getAllByRole("button", { name: "閉じる" }).at(-1)!,
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "video-desk へ送る" }),
      ).toBeNull(),
    );
    await waitFor(() => expect(document.activeElement).toBe(opener));

    // the label chosen last is chosen at first, and one there already is told so
    await fireEvent.click(opener);
    const again = await screen.findByRole("dialog", {
      name: "video-desk へ送る",
    });
    await waitFor(() =>
      expect(
        (within(again).getByLabelText("送り先のラベル") as HTMLSelectElement)
          .value,
      ).toBe("b2"),
    );
    await fireEvent.click(within(again).getByRole("button", { name: "送る" }));
    expect(await within(again).findByText("1枚は既にありました")).toBeTruthy();
    expect(results()).toEqual(["1枚目: 既にありました（ラベルを足しました）"]);
  });

  it("hands on the pictures chosen on the shelf, telling of each, also when some fail", async () => {
    const desk = new FakeDesk();
    withLabels(desk);
    const [a, b, c] = [
      desk.shelved("gacha"),
      desk.shelved("import"),
      desk.shelved("edit"),
    ];
    desk.refusedPictures.set(b.id, "video-desk answered HTTP 500 (storage)");
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    await fireEvent.click(screen.getByRole("button", { name: "選ぶ" }));
    for (const one of [c, b, a]) {
      await fireEvent.click(shelfCell(one.id));
    }
    const chosen = screen.getByRole("group", { name: "選んだ絵" });
    await fireEvent.click(
      within(chosen).getByRole("button", { name: "video-desk へ送る" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "video-desk へ送る",
    });
    expect(within(dialog).getByText("3枚を送ります")).toBeTruthy();
    await within(dialog).findByLabelText("送り先のラベル");
    await fireEvent.click(within(dialog).getByRole("button", { name: "送る" }));
    expect(
      await within(dialog).findByText(
        "3枚中、2枚が入りました。1枚は送れませんでした",
      ),
    ).toBeTruthy();
    expect(results()).toEqual([
      "1枚目: 入りました",
      "2枚目: 送れませんでした: video-desk が HTTP 500 で断りました（storage）",
      "3枚目: 入りました",
    ]);
    expect(desk.sent.at(-1)?.body).toEqual({
      label: "a1",
      pictures: [c.id, b.id, a.id],
    });
  });

  it("hands on a character's pictures from the characters", async () => {
    const desk = new FakeDesk();
    withLabels(desk);
    const [a, b] = [desk.shelved("gacha"), desk.shelved("gacha")];
    desk.character({ name: "Sample Robot" }, [b.id, a.id]);
    desk.character({ name: "Sample Cat" });
    await opened(desk);
    go("characters");
    await screen.findByText("Sample Robot");
    expect(
      (
        screen.getByRole("button", {
          name: "「Sample Cat」の束を video-desk へ送る",
        }) as HTMLButtonElement
      ).disabled,
      "nothing to hand on",
    ).toBe(true);
    await fireEvent.click(
      screen.getByRole("button", {
        name: "「Sample Robot」の束を video-desk へ送る",
      }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "video-desk へ送る",
    });
    expect(
      within(dialog).getByText("キャラクター「Sample Robot」の束を送ります"),
    ).toBeTruthy();
    expect(
      within(dialog).queryByText(/参照は9枚まで/),
      "said in the character",
    ).toBeNull();
    await within(dialog).findByLabelText("送り先のラベル");
    await fireEvent.click(within(dialog).getByRole("button", { name: "送る" }));
    expect(await within(dialog).findByText("2枚が入りました")).toBeTruthy();
    expect(desk.sent.at(-1)?.body).toEqual({ label: "a1", character: 1 });
    expect(
      [...dialog.querySelectorAll<HTMLElement>("[data-sent]")].map(
        (row) => row.dataset.sent,
      ),
    ).toEqual([String(b.id), String(a.id)]);

    // the bundle tells how many video-desk takes, now that it is set
    await fireEvent.click(
      within(dialog).getAllByRole("button", { name: "閉じる" }).at(-1)!,
    );
    await fireEvent.click(
      screen.getByRole("button", { name: "「Sample Robot」を変える" }),
    );
    expect(
      await screen.findByText(
        "先頭から順に使います（video-desk の参照は9枚まで）",
      ),
    ).toBeTruthy();
  });

  it("tells why the labels cannot be had while video-desk is stopped, and lets the rest go on", async () => {
    const desk = new FakeDesk();
    withLabels(desk);
    desk.videoDeskDown = "video-desk cannot be reached";
    desk.shelved("gacha");
    const a = desk.shelved("gacha");
    await opened(desk);
    go("shelf");
    await screen.findByRole("heading", { name: "棚" });
    await fireEvent.click(shelfCell(a.id));
    const viewer = await screen.findByRole("dialog", { name: /^本番/ });
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "video-desk へ送る" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "video-desk へ送る",
    });
    expect((await within(dialog).findByRole("alert")).textContent?.trim()).toBe(
      "ラベルを取れません: video-desk に届きません",
    );
    expect(within(dialog).queryByRole("button", { name: "送る" })).toBeNull();
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("再試行"),
    );
    // once it is back, the labels come
    desk.videoDeskDown = null;
    await fireEvent.click(
      within(dialog).getByRole("button", { name: "再試行" }),
    );
    expect(await within(dialog).findByLabelText("送り先のラベル")).toBeTruthy();

    // the rest of the desk does not wait for it
    desk.videoDeskDown = "video-desk did not answer in 30 seconds";
    await fireEvent.click(
      within(dialog).getAllByRole("button", { name: "閉じる" }).at(-1)!,
    );
    await fireEvent.click(
      within(viewer).getByRole("button", { name: "次の絵" }),
    );
    expect(
      await screen.findByRole("dialog", { name: /^本番 2\/2/ }),
    ).toBeTruthy();
  });
});
