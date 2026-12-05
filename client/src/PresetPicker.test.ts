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

  it("offers seeding default presets and opening the sets screen from empty state without duplicate navigation buttons", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });

    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    const dialog = await screen.findByRole("dialog", { name: "プリセット" });
    await within(dialog).findByRole("button", {
      name: "定番プリセットを取り込む",
    });
    // Single navigation button in footer (not duplicated in empty state)
    expect(
      within(dialog).getAllByRole("button", {
        name: "プロンプトセット画面を開く",
      }),
    ).toHaveLength(1);

    // "その他" tab has no built-in presets -> no seed button
    await fireEvent.click(within(dialog).getByRole("tab", { name: "その他" }));
    expect(
      within(dialog).queryByRole("button", {
        name: "定番プリセットを取り込む",
      }),
    ).toBeNull();

    // "キャラ" tab has no built-in presets -> no seed button, offers navigation to /characters
    await fireEvent.click(within(dialog).getByRole("tab", { name: "キャラ" }));
    expect(
      within(dialog).queryByRole("button", {
        name: "定番プリセットを取り込む",
      }),
    ).toBeNull();
    expect(
      within(dialog).getByRole("button", {
        name: "キャラクター画面を開く",
      }),
    ).toBeTruthy();

    // Switch back to "すべて" and import defaults
    await fireEvent.click(within(dialog).getByRole("tab", { name: "すべて" }));
    await fireEvent.click(
      within(dialog).getByRole("button", {
        name: "定番プリセットを取り込む",
      }),
    );
    await within(dialog).findByText("バストアップ");
    expect(desk.sets.length).toBeGreaterThan(0);

    // Clicking character screen link from "キャラ" tab navigates to /characters
    await fireEvent.click(within(dialog).getByRole("tab", { name: "キャラ" }));
    await fireEvent.click(
      within(dialog).getByRole("button", {
        name: "キャラクター画面を開く",
      }),
    );
    await waitFor(() => expect(router.screen).toBe("characters"));
    expect(screen.queryByRole("dialog")).toBeNull();

    // Footer link on non-character tab opens sets screen
    go("gacha");
    await fireEvent.click(
      await screen.findByRole("button", { name: "プリセット" }),
    );
    const dialog2 = await screen.findByRole("dialog", { name: "プリセット" });
    await fireEvent.click(
      within(dialog2).getByRole("button", {
        name: "プロンプトセット画面を開く",
      }),
    );
    await waitFor(() => expect(router.screen).toBe("sets"));
  });

  it("matches character presets containing LoRAs even after the LoRA strength is changed", async () => {
    const desk = new FakeDesk();
    desk.characters = [
      {
        id: 30,
        name: "LoRAキャラ",
        reading: "ろーらきゃら",
        memo: "",
        tags: "<lora:hero_char:0.8>, 1girl, red hair",
        description: "",
        pictures: [],
        created: 1,
        updated: 1,
      },
    ];
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });

    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    let dialog = await screen.findByRole("dialog", { name: "プリセット" });
    await within(dialog).findByText("LoRAキャラ");
    const charRow = dialog.querySelector('[data-preset-character="30"]')!;
    await fireEvent.click(
      within(charRow as HTMLElement).getByRole("button", { name: "挿入" }),
    );
    expect(promptField().value).toBe("<lora:hero_char:0.8>, 1girl, red hair");
    await fireEvent.click(within(dialog).getByRole("button", { name: "完了" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    // Change the LoRA strength in the prompt
    const area = promptField();
    area.value = "<lora:hero_char:0.6>, 1girl, red hair";
    await fireEvent.input(area, { inputType: "insertFromPaste" });

    // Reopen PresetPicker: character is still recognized as inserted and can be removed cleanly
    await fireEvent.click(screen.getByRole("button", { name: "プリセット" }));
    dialog = await screen.findByRole("dialog", { name: "プリセット" });
    await within(dialog).findByText("LoRAキャラ");
    const charRow2 = dialog.querySelector('[data-preset-character="30"]')!;
    const toggleBtn = within(charRow2 as HTMLElement).getByRole("button", {
      name: "解除",
    });
    expect(toggleBtn.getAttribute("aria-pressed")).toBe("true");
    await fireEvent.click(toggleBtn);
    expect(promptField().value).toBe("");
  });

  it("provides clear state and feedback for reference-image-only characters in EditForm", async () => {
    const desk = new FakeDesk();
    desk.characters = [
      {
        id: 40,
        name: "参照のみキャラ",
        reading: "さんしょうのみ",
        memo: "",
        tags: "",
        description: "",
        pictures: [
          {
            id: 201,
            role: "正面",
            width: 512,
            height: 512,
            picture: "/api/finals/201/picture",
            small: "/api/finals/201/small",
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
    await within(dialog).findByText("参照のみキャラ");

    const charRow = dialog.querySelector(
      '[data-preset-character="40"]',
    ) as HTMLElement;
    const checkbox = within(dialog).getByLabelText(
      "参照画像も入力へ入れる",
    ) as HTMLInputElement;

    // Unchecking "参照画像も入力へ入れる" disables the button instead of silently no-oping
    await fireEvent.click(checkbox);
    expect(checkbox.checked).toBe(false);
    expect(
      (
        within(charRow).getByRole("button", {
          name: "画像を入れる",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);

    // Re-checking enables applying reference pictures and shows clear status feedback
    await fireEvent.click(checkbox);
    const applyBtn = within(charRow).getByRole("button", {
      name: "画像を入れる",
    }) as HTMLButtonElement;
    expect(applyBtn.disabled).toBe(false);
    applyBtn.focus();
    await fireEvent.click(applyBtn);

    expect(edit.draft.inputs).toEqual([201]);
    expect(within(dialog).getByRole("status").textContent).toContain(
      "「参照のみキャラ」の参照画像を入力へ入れました",
    );
    const doneBtn = within(charRow).getByRole("button", {
      name: "追加済み",
    }) as HTMLButtonElement;
    expect(doneBtn.disabled).toBe(true);
    expect(document.activeElement).not.toBe(document.body);
  });
});
