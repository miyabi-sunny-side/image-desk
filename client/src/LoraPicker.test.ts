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
import { feed } from "./lib/feed.svelte";
import { emptyDraft } from "./lib/form";
import { loras } from "./lib/loras.svelte";
import { panels } from "./lib/panels.svelte";
import { go, router } from "./lib/router.svelte";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(dictionary.state).toBe("ready"));
  await waitFor(() => expect(loras.state).toBe("ready"));
}

function promptField(): HTMLTextAreaElement {
  return screen.getByLabelText("プロンプト") as HTMLTextAreaElement;
}

describe("LoraPicker and LoraChips", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    panels.history = false;
    panels.saving = null;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("opens from GachaForm, filters by family and search, adds/removes LoRAs, and updates button count", async () => {
    const desk = new FakeDesk();
    desk.lora({
      name: "sea_view",
      title: "Sea View Style",
      family: "sdxl",
      trained_words: ["soft light", "calm sea"],
      strength: 0.7,
      preview: { url: "/api/loras/1/preview", level: 1 },
    });
    desk.lora({
      name: "anima_ink",
      title: "Anima Ink",
      family: "anima",
      trained_words: ["ink wash"],
      strength: 0.9,
    });
    desk.lora({
      name: "fetching_xl",
      title: "Fetching XL",
      family: "sdxl",
      state: "fetching",
    });

    await opened(desk);
    const modelSelect = await screen.findByRole("combobox", { name: "モデル" });
    await fireEvent.change(modelSelect, { target: { value: "tall-xl" } });

    // No chips rendered when 0 LoRAs applied
    expect(screen.queryByRole("list", { name: "適用中の LoRA" })).toBeNull();

    await fireEvent.click(screen.getByRole("button", { name: "LoRA" }));
    const dialog = await screen.findByRole("dialog", { name: "LoRA を選ぶ" });

    // Default filter is "この系統のみ" (sdxl)
    expect(within(dialog).getByText("sea_view")).toBeTruthy();
    expect(within(dialog).queryByText("anima_ink")).toBeNull();

    // Unready LoRA is disabled with reason
    const fetchingRow = dialog.querySelector(
      '[data-picker-lora="fetching_xl"]',
    ) as HTMLElement;
    expect(within(fetchingRow).getByText("未取得")).toBeTruthy();
    expect(
      (
        within(fetchingRow).getByRole("button", {
          name: "追加",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);

    // Switch to "すべて" to see other family disabled with reason
    await fireEvent.click(within(dialog).getByRole("tab", { name: "すべて" }));
    const animaRow = dialog.querySelector(
      '[data-picker-lora="anima_ink"]',
    ) as HTMLElement;
    expect(within(animaRow).getByText("別の系統")).toBeTruthy();
    expect(
      (
        within(animaRow).getByRole("button", {
          name: "追加",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);

    // Search by trigger word
    await fireEvent.input(within(dialog).getByLabelText("LoRA を検索"), {
      target: { value: "calm sea" },
    });
    expect(within(dialog).getByText("sea_view")).toBeTruthy();
    expect(within(dialog).queryByText("anima_ink")).toBeNull();

    // Add sea_view; modal stays open and prompt is updated
    const seaRow = dialog.querySelector(
      '[data-picker-lora="sea_view"]',
    ) as HTMLElement;
    await fireEvent.click(within(seaRow).getByRole("button", { name: "追加" }));
    expect(promptField().value).toBe(
      "<lora:sea_view:0.7>, soft light, calm sea",
    );
    expect(screen.getByRole("dialog", { name: "LoRA を選ぶ" })).toBeTruthy();
    expect(
      within(seaRow)
        .getByRole("button", { name: "解除" })
        .getAttribute("aria-pressed"),
    ).toBe("true");

    // Close modal; button now shows count
    await fireEvent.click(within(dialog).getByRole("button", { name: "完了" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByRole("button", { name: "LoRA (1)" })).toBeTruthy();
  });

  it("adjusts strength, adds missing triggers, removes LoRA via chips, and syncs with manual edits and submit", async () => {
    const desk = new FakeDesk();
    desk.lora({
      name: "sea_view",
      family: "sdxl",
      trained_words: ["soft light", "calm sea"],
      strength: 0.7,
    });

    await opened(desk);
    const modelSelect = await screen.findByRole("combobox", { name: "モデル" });
    await fireEvent.change(modelSelect, { target: { value: "tall-xl" } });

    // Manually type a LoRA without triggers
    const area = promptField();
    area.focus();
    area.value = "1girl, <lora:sea_view:0.7>";
    await fireEvent.input(area, { inputType: "insertFromPaste" });

    const chip = (
      await screen.findByRole("list", { name: "適用中の LoRA" })
    ).querySelector('[data-lora-chip="sea_view"]') as HTMLElement;
    expect(chip).toBeTruthy();

    // Increase strength with ＋
    await fireEvent.click(
      within(chip).getByRole("button", { name: "sea_view の強度を上げる" }),
    );
    expect(promptField().value).toBe("1girl, <lora:sea_view:0.8>");

    // Direct number input
    await fireEvent.change(within(chip).getByLabelText("sea_view の強度"), {
      target: { value: "1.2" },
    });
    expect(promptField().value).toBe("1girl, <lora:sea_view:1.2>");

    // Add missing triggers via button
    await fireEvent.click(
      within(chip).getByRole("button", { name: "トリガー追加" }),
    );
    expect(promptField().value).toBe(
      "1girl, <lora:sea_view:1.2>, soft light, calm sea",
    );
    // Button disappears once all triggers are present
    expect(
      within(chip).queryByRole("button", { name: "トリガー追加" }),
    ).toBeNull();

    // Submit gacha and verify request body carries the prompt with LoRA
    await fireEvent.submit(document.querySelector("form.gacha-form")!);
    await waitFor(() =>
      expect(
        desk.sent.some(
          (req) => req.method === "POST" && req.path === "/api/gachas",
        ),
      ).toBe(true),
    );
    const asked = desk.sent.find(
      (req) => req.method === "POST" && req.path === "/api/gachas",
    )?.body as { positive: string };
    expect(asked.positive).toBe(
      "1girl, <lora:sea_view:1.2>, soft light, calm sea",
    );

    // Switch model to anima -> chip shows family mismatch warning
    await fireEvent.change(modelSelect, { target: { value: "square-turbo" } });
    await waitFor(() =>
      expect(within(chip).getByText("別の系統")).toBeTruthy(),
    );

    // Remove LoRA via chip × button
    await fireEvent.click(
      within(chip).getByRole("button", { name: "sea_view を外す" }),
    );
    expect(promptField().value).toBe("1girl");
    expect(screen.queryByRole("list", { name: "適用中の LoRA" })).toBeNull();
  });

  it("navigates to /loras from empty state when no LoRAs are installed", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await screen.findByRole("combobox", { name: "モデル" });

    await fireEvent.click(screen.getByRole("button", { name: "LoRA" }));
    const dialog = await screen.findByRole("dialog", { name: "LoRA を選ぶ" });
    expect(
      within(dialog).getByText(/導入済みの LoRA はまだありません/),
    ).toBeTruthy();

    // Only one screen navigation button in the modal (no duplicate in empty state)
    const buttons = within(dialog).getAllByRole("button", {
      name: "LoRA 画面で導入する",
    });
    expect(buttons).toHaveLength(1);
    await fireEvent.click(buttons[0]);
    await waitFor(() => expect(router.screen).toBe("loras"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("inserts and removes comma/parenthesis triggers without duplication using lora.insert", async () => {
    const desk = new FakeDesk();
    desk.lora({
      name: "compound_xl",
      family: "sdxl",
      trained_words: ["1girl, red hair", "(glowing eyes)", "akagi (kancolle)"],
      strength: 0.8,
    });
    await opened(desk);
    const modelSelect = await screen.findByRole("combobox", { name: "モデル" });
    await fireEvent.change(modelSelect, { target: { value: "tall-xl" } });

    await fireEvent.click(screen.getByRole("button", { name: "LoRA" }));
    const dialog = await screen.findByRole("dialog", { name: "LoRA を選ぶ" });
    const row = dialog.querySelector(
      '[data-picker-lora="compound_xl"]',
    ) as HTMLElement;
    await fireEvent.click(within(row).getByRole("button", { name: "追加" }));
    expect(promptField().value).toBe(
      "<lora:compound_xl:0.8>, 1girl\\, red hair, \\(glowing eyes\\), akagi (kancolle)",
    );

    await fireEvent.click(within(dialog).getByRole("button", { name: "完了" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    const chip = (
      await screen.findByRole("list", { name: "適用中の LoRA" })
    ).querySelector('[data-lora-chip="compound_xl"]') as HTMLElement;
    // All compound triggers are detected as present -> no "トリガー追加" button
    expect(
      within(chip).queryByRole("button", { name: "トリガー追加" }),
    ).toBeNull();

    // Remove one trigger manually -> "トリガー追加" reappears and adds only that escaped trigger once
    const area = promptField();
    area.value = "<lora:compound_xl:0.8>, \\(glowing eyes\\), akagi (kancolle)";
    await fireEvent.input(area, { inputType: "insertFromPaste" });
    const addTriggerBtn = await within(chip).findByRole("button", {
      name: "トリガー追加",
    });
    await fireEvent.click(addTriggerBtn);
    expect(promptField().value).toBe(
      "<lora:compound_xl:0.8>, \\(glowing eyes\\), akagi (kancolle), 1girl\\, red hair",
    );
    expect(
      within(chip).queryByRole("button", { name: "トリガー追加" }),
    ).toBeNull();

    // Reset to original order and remove via chip × -> removes LoRA and all escaped triggers cleanly
    area.value =
      "<lora:compound_xl:0.8>, 1girl\\, red hair, \\(glowing eyes\\), akagi (kancolle)";
    await fireEvent.input(area, { inputType: "insertFromPaste" });
    await fireEvent.click(
      within(chip).getByRole("button", { name: "compound_xl を外す" }),
    );
    expect(promptField().value).toBe("");
  });

  it("handles duplicate LoRAs consistently across count, warning, strength edit, and removal, and shows reason on applied mismatched LoRAs", async () => {
    const desk = new FakeDesk();
    desk.lora({
      name: "sea_view",
      family: "sdxl",
      strength: 0.7,
    });
    await opened(desk);
    const modelSelect = await screen.findByRole("combobox", { name: "モデル" });
    await fireEvent.change(modelSelect, { target: { value: "tall-xl" } });

    const area = promptField();
    area.value = "1girl, <lora:sea_view:0.8>, <lora:SEA_VIEW:9.0>";
    await fireEvent.input(area, { inputType: "insertFromPaste" });

    // Count matches deduplicated chip count (1)
    expect(screen.getByRole("button", { name: "LoRA (1)" })).toBeTruthy();
    const list = await screen.findByRole("list", { name: "適用中の LoRA" });
    expect(list.querySelectorAll("[data-lora-chip]")).toHaveLength(1);
    const chip = list.querySelector(
      '[data-lora-chip="sea_view"]',
    ) as HTMLElement;
    // Invalid strength on the 2nd occurrence is still warned on the chip
    expect(within(chip).getByText("強度が−5〜5の外")).toBeTruthy();

    // Strength edit updates all occurrences and clears the warning
    await fireEvent.click(
      within(chip).getByRole("button", { name: "sea_view の強度を上げる" }),
    );
    expect(promptField().value).toBe(
      "1girl, <lora:sea_view:0.9>, <lora:SEA_VIEW:0.9>",
    );
    expect(within(chip).queryByText("強度が−5〜5の外")).toBeNull();

    // Switch to Anima and open LoraPicker -> applied mismatched LoRA shows reason and can still be removed
    await fireEvent.change(modelSelect, { target: { value: "square-turbo" } });
    await fireEvent.click(screen.getByRole("button", { name: "LoRA (1)" }));
    const dialog = await screen.findByRole("dialog", { name: "LoRA を選ぶ" });
    await fireEvent.click(within(dialog).getByRole("tab", { name: "すべて" }));
    const seaRow = dialog.querySelector(
      '[data-picker-lora="sea_view"]',
    ) as HTMLElement;
    expect(within(seaRow).getByText("別の系統")).toBeTruthy();
    const removeInPicker = within(seaRow).getByRole("button", {
      name: "解除",
    }) as HTMLButtonElement;
    expect(removeInPicker.disabled).toBe(false);
    await fireEvent.click(removeInPicker);
    // Both duplicate occurrences are removed
    expect(promptField().value).toBe("1girl");
  });

  it("restores strength on empty input, syncs DOM on out-of-range clamp, and restores focus after chip removal", async () => {
    const desk = new FakeDesk();
    desk.lora({ name: "first_xl", family: "sdxl", strength: 0.7 });
    desk.lora({ name: "second_xl", family: "sdxl", strength: 0.5 });
    await opened(desk);
    const modelSelect = await screen.findByRole("combobox", { name: "モデル" });
    await fireEvent.change(modelSelect, { target: { value: "tall-xl" } });

    // Comma-less LoRAs work in chips as well
    const area = promptField();
    area.value = "1girl <lora:first_xl:0.7> <lora:second_xl:5.0> smile";
    await fireEvent.input(area, { inputType: "insertFromPaste" });

    const list = await screen.findByRole("list", { name: "適用中の LoRA" });
    const firstChip = list.querySelector(
      '[data-lora-chip="first_xl"]',
    ) as HTMLElement;
    const secondChip = list.querySelector(
      '[data-lora-chip="second_xl"]',
    ) as HTMLElement;

    // Empty strength input restores previous value instead of coercing to 0.0
    const firstInput = within(firstChip).getByLabelText(
      "first_xl の強度",
    ) as HTMLInputElement;
    firstInput.value = "";
    await fireEvent.change(firstInput, { target: { value: "" } });
    expect(promptField().value).toContain("<lora:first_xl:0.7>");
    expect(firstInput.value).toBe("0.7");

    // Out-of-range input when already at 5.0 clamps and synchronizes the DOM display value
    const secondInput = within(secondChip).getByLabelText(
      "second_xl の強度",
    ) as HTMLInputElement;
    secondInput.value = "9";
    await fireEvent.change(secondInput, { target: { value: "9" } });
    expect(promptField().value).toContain("<lora:second_xl:5.0>");
    expect(secondInput.value).toBe("5");

    // Lower bound clamp also synchronizes DOM display
    firstInput.value = "-9";
    await fireEvent.change(firstInput, { target: { value: "-9" } });
    expect(promptField().value).toContain("<lora:first_xl:-5.0>");
    expect(firstInput.value).toBe("-5");

    // Removing the first chip moves focus to the adjacent chip's remove button
    const firstRemove = within(firstChip).getByRole("button", {
      name: "first_xl を外す",
    });
    firstRemove.focus();
    await fireEvent.click(firstRemove);
    await waitFor(() => {
      const nextRemove = screen.getByRole("button", {
        name: "second_xl を外す",
      });
      expect(document.activeElement).toBe(nextRemove);
    });

    // Removing the last remaining chip moves focus to the positive prompt field (not document.body)
    const secondRemove = screen.getByRole("button", {
      name: "second_xl を外す",
    });
    await fireEvent.click(secondRemove);
    await waitFor(() => {
      expect(screen.queryByRole("list", { name: "適用中の LoRA" })).toBeNull();
      expect(document.activeElement).toBe(promptField());
    });
    expect(promptField().value).toBe("1girl smile");
  });
});
