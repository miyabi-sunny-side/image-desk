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
import { panels } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(dictionary.state).toBe("ready"));
}

function promptField(label = "プロンプト"): HTMLTextAreaElement {
  return screen.getByLabelText(label) as HTMLTextAreaElement;
}

describe("PresetPicker", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
    edit.draft = {
      model: null,
      also: [],
      inputs: [],
      prompt: "",
      count: 1,
      seed: null,
    };
    edit.errors = {};
    edit.note = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    panels.history = false;
    panels.saving = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("opens from GachaForm, filters by category and search, and toggles multiple presets without closing", async () => {
    const desk = new FakeDesk();
    desk.sets = [
      {
        id: 1,
        label: "バストアップ",
        reading: "ばすとあっぷ",
        body: "upper body, looking at viewer",
        category: "composition",
      },
      {
        id: 2,
        label: "ピースサイン",
        reading: "ぴーすさいん",
        body: "peace sign, smile",
        category: "pose",
      },
    ];
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });

    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    const dialog = await screen.findByRole("dialog", { name: "プリセット" });
    await within(dialog).findByText("バストアップ");

    // Insert first preset; modal remains open
    const bustRow = dialog.querySelector('[data-preset-set="1"]')!;
    const bustBtn = within(bustRow as HTMLElement).getByRole("button", {
      name: "挿入",
    });
    await fireEvent.click(bustBtn);
    expect(promptField().value).toBe("upper body, looking at viewer");
    expect(screen.getByRole("dialog", { name: "プリセット" })).toBeTruthy();
    expect(
      within(bustRow as HTMLElement)
        .getByRole("button", { name: "解除" })
        .getAttribute("aria-pressed"),
    ).toBe("true");

    // Filter to pose tab and insert second preset
    await fireEvent.click(
      within(dialog).getByRole("tab", { name: "ポーズ・動き" }),
    );
    expect(within(dialog).queryByText("バストアップ")).toBeNull();
    const poseRow = dialog.querySelector('[data-preset-set="2"]')!;
    await fireEvent.click(
      within(poseRow as HTMLElement).getByRole("button", { name: "挿入" }),
    );
    expect(promptField().value).toBe(
      "upper body, looking at viewer, peace sign, smile",
    );

    // Search by reading on "all" tab
    await fireEvent.click(within(dialog).getByRole("tab", { name: "すべて" }));
    await fireEvent.input(within(dialog).getByLabelText("プリセットを検索"), {
      target: { value: "ばすと" },
    });
    expect(within(dialog).getByText("バストアップ")).toBeTruthy();
    expect(within(dialog).queryByText("ピースサイン")).toBeNull();

    // Toggle off the first preset
    const bustRow2 = dialog.querySelector('[data-preset-set="1"]')!;
    await fireEvent.click(
      within(bustRow2 as HTMLElement).getByRole("button", { name: "解除" }),
    );
    expect(promptField().value).toBe("peace sign, smile");

    // Close via 完了
    await fireEvent.click(within(dialog).getByRole("button", { name: "完了" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("inserts character tags or description according to the selected model family", async () => {
    const desk = new FakeDesk();
    desk.characters = [
      {
        id: 10,
        name: "赤髪の子",
        reading: "あかがみのこ",
        memo: "",
        tags: "1girl, red hair, blue eyes",
        description: "A girl with red hair and blue eyes",
        pictures: [],
        created: 1,
        updated: 1,
      },
    ];
    await opened(desk);
    const modelSelect = (await screen.findByRole("combobox", {
      name: "モデル",
    })) as HTMLSelectElement;

    // Anima (tags family)
    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    let dialog = await screen.findByRole("dialog", { name: "プリセット" });
    await within(dialog).findByText("赤髪の子");
    const charRow = dialog.querySelector('[data-preset-character="10"]')!;
    await fireEvent.click(
      within(charRow as HTMLElement).getByRole("button", { name: "挿入" }),
    );
    expect(promptField().value).toBe("1girl, red hair, blue eyes");
    await fireEvent.click(within(dialog).getByRole("button", { name: "完了" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    // Switch to krea2 (words family)
    form.draft.positive = "";
    await fireEvent.change(modelSelect, { target: { value: "plain-krea" } });
    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    dialog = await screen.findByRole("dialog", { name: "プリセット" });
    await within(dialog).findByText("赤髪の子");
    const charRow2 = dialog.querySelector('[data-preset-character="10"]')!;
    await fireEvent.click(
      within(charRow2 as HTMLElement).getByRole("button", { name: "挿入" }),
    );
    expect(promptField().value).toBe("A girl with red hair and blue eyes");
  });

  it("inserts character description and brings reference pictures in EditForm", async () => {
    const desk = new FakeDesk();
    desk.characters = [
      {
        id: 20,
        name: "旅人",
        reading: "たびびと",
        memo: "",
        tags: "1girl, cloak",
        description: "A traveler wearing a cloak",
        pictures: [
          {
            id: 101,
            role: "正面",
            width: 512,
            height: 512,
            picture: "/api/finals/101/picture",
            small: "/api/finals/101/small",
          },
          {
            id: 102,
            role: "全身",
            width: 512,
            height: 512,
            picture: "/api/finals/102/picture",
            small: "/api/finals/102/small",
          },
        ],
        created: 1,
        updated: 1,
      },
    ];
    go("edit");
    await opened(desk);
    await screen.findByLabelText("指示");

    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    const dialog = await screen.findByRole("dialog", { name: "プリセット" });
    await within(dialog).findByText("旅人");
    const checkbox = within(dialog).getByLabelText(
      "参照画像も入力へ入れる",
    ) as HTMLInputElement;
    expect(checkbox.checked).toBe(true);

    const charRow = dialog.querySelector('[data-preset-character="20"]')!;
    await fireEvent.click(
      within(charRow as HTMLElement).getByRole("button", { name: "挿入" }),
    );
    expect(promptField("指示").value).toBe("A traveler wearing a cloak");
    expect(edit.draft.inputs).toEqual([101, 102]);
  });

  it("offers seeding default presets and opening the sets screen from empty state", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });

    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    const dialog = await screen.findByRole("dialog", { name: "プリセット" });
    const seedBtn = await within(dialog).findByRole("button", {
      name: "定番プリセットを取り込む",
    });
    await fireEvent.click(seedBtn);
    await within(dialog).findByText("バストアップ");
    expect(desk.sets.length).toBeGreaterThan(0);

    // Footer link opens sets screen
    await fireEvent.click(
      within(dialog).getByRole("button", {
        name: "プロンプトセット画面を開く",
      }),
    );
    await waitFor(() => expect(router.screen).toBe("sets"));
  });
});
