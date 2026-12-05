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
import { toScreen } from "./shell";

async function opened(desk: FakeDesk) {
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
  await waitFor(() =>
    expect(screen.getByRole("main").dataset.state).toBe("ready"),
  );
  await waitFor(() => expect(dictionary.state).toBe("ready"));
  await waitFor(() => expect(loras.state).toBe("ready"));
}

/** Opens the gachas with a model of SDXL chosen. */
async function drawing(desk: FakeDesk) {
  await opened(desk);
  const picker = await screen.findByRole("combobox", { name: "モデル" });
  await fireEvent.change(picker, { target: { value: "tall-xl" } });
}

function field(label = "プロンプト"): HTMLTextAreaElement {
  return screen.getByLabelText(label) as HTMLTextAreaElement;
}

async function write(text: string, label = "プロンプト", kind = "insertText") {
  const area = field(label);
  area.focus();
  area.value = text;
  area.setSelectionRange(text.length, text.length);
  await fireEvent.input(area, { inputType: kind });
}

function row(name: string): HTMLElement {
  const found = [...document.querySelectorAll<HTMLElement>("[data-lora]")].find(
    (one) => one.querySelector(".name")?.firstChild?.textContent === name,
  );
  if (found === undefined) {
    throw new Error(`no LoRA ${name}`);
  }
  return found;
}

function rows(): string[] {
  return [...document.querySelectorAll<HTMLElement>("[data-lora]")].map(
    (one) => one.querySelector(".name")?.firstChild?.textContent ?? "",
  );
}

async function openScreen() {
  await toScreen("LoRA");
  await waitFor(() => expect(router.screen).toBe("loras"));
}

/** A desk with LoRAs in each state there is. */
function stocked(): FakeDesk {
  const desk = new FakeDesk();
  desk.lora({
    name: "sea_view",
    trained_words: ["soft light"],
    strength: 0.7,
    preview: { url: "/previews/sea.png", level: 1 },
  });
  desk.lora({ name: "anima_glow", family: "anima" });
  desk.lora({ name: "next_up", state: "waiting" });
  desk.lora({
    name: "coming_in",
    state: "fetching",
    progress: { done: 42_000_000, total: 84_000_000 },
  });
  desk.lora({ name: "cut_off", state: "failed", error: "the file is cut off" });
  desk.lora({ name: "held_up", state: "stopped" });
  desk.lora({ name: "unknown_base", family: null, base_model: "Other" });
  return desk;
}

describe("the LoRAs", () => {
  beforeEach(() => {
    window.localStorage.clear();
    form.draft = emptyDraft();
    form.errors = {};
    form.refused = null;
  });

  afterEach(() => {
    cleanup();
    feed.stop();
    dictionary.stop();
    loras.stop();
    loras.list = [];
    loras.state = "loading";
    panels.tags = false;
    go("gacha");
    vi.unstubAllGlobals();
  });

  it("are listed on a screen of their own, each with its fetch where it is, and narrowed by their family", async () => {
    const desk = stocked();
    await opened(desk);
    expect(
      screen.getByRole("banner").textContent,
      "told wherever the page is",
    ).toContain("LoRA 50%");
    await openScreen();
    expect(window.location.pathname).toBe("/loras");
    const said = (name: string) => row(name).textContent?.replace(/\s+/g, " ");
    expect(said("sea_view")).toContain("SDXL 強度 0.7");
    expect(said("sea_view")).toContain("soft light");
    expect(said("sea_view")).toContain("導入済み");
    expect(row("sea_view").querySelector("img")?.getAttribute("src")).toBe(
      "/previews/sea.png",
    );
    expect(said("anima_glow")).toContain("画像なし");
    expect(said("next_up")).toContain("取得待ち");
    expect(said("coming_in")).toContain("取得中 50%（42 MB / 84 MB）");
    expect(said("cut_off")).toContain("失敗: the file is cut off");
    expect(said("held_up")).toContain("中止（再開できます）");
    expect(said("unknown_base")).toContain("系統が未定（選ぶまで使えません）");

    // one place for what a fetch can be asked next: stopped while it goes on, taken up again
    // once it stopped or failed, and nothing once the LoRA is here
    const asks = (name: string) =>
      within(row(name))
        .getAllByRole("button")
        .map((one) =>
          one.getAttribute("aria-label")?.replace(`「${name}」`, ""),
        );
    expect(asks("sea_view")).toEqual(["を変える", "を消す"]);
    expect(asks("next_up")).toEqual(["の取得を中止", "を変える", "を消す"]);
    expect(asks("coming_in")).toEqual(["の取得を中止", "を変える", "を消す"]);
    expect(asks("cut_off")).toEqual(["の取得を再開", "を変える", "を消す"]);
    expect(asks("held_up")).toEqual(["の取得を再開", "を変える", "を消す"]);
    expect(row("sea_view").querySelector("button:disabled")).toBeNull();

    const family = screen.getByLabelText("系統");
    await fireEvent.change(family, { target: { value: "none" } });
    expect(rows()).toEqual(["unknown_base"]);
    await fireEvent.change(family, { target: { value: "anima" } });
    expect(rows()).toEqual(["anima_glow"]);
  });

  it("are installed from an address, stopped, taken up again, changed and removed with their files", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    await openScreen();
    const source = screen.getByLabelText("CivitaiのURLかモデルID");
    await fireEvent.input(source, { target: { value: "nothing here" } });
    await fireEvent.click(screen.getByRole("button", { name: "導入" }));
    expect(
      await screen.findByText("導入できませんでした: the source names no LoRA"),
    ).toBeTruthy();

    await fireEvent.input(source, {
      target: { value: "https://civitai.example/models/123" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "導入" }));
    await waitFor(() => expect(rows()).toEqual(["sample_1"]));
    await waitFor(() => expect((source as HTMLInputElement).value).toBe(""));
    expect(row("sample_1").textContent).toContain("取得待ち");

    await fireEvent.click(
      within(row("sample_1")).getByRole("button", {
        name: "「sample_1」の取得を中止",
      }),
    );
    await waitFor(() =>
      expect(row("sample_1").textContent).toContain("中止（再開できます）"),
    );
    await fireEvent.click(
      within(row("sample_1")).getByRole("button", {
        name: "「sample_1」の取得を再開",
      }),
    );
    await waitFor(() =>
      expect(row("sample_1").textContent).toContain("取得待ち"),
    );

    await fireEvent.click(
      within(row("sample_1")).getByRole("button", {
        name: "「sample_1」を変える",
      }),
    );
    const editor = await screen.findByRole("dialog", { name: "LoRAを変える" });
    await fireEvent.input(within(editor).getByLabelText(/名前/), {
      target: { value: "soft_sea" },
    });
    await fireEvent.input(within(editor).getByLabelText(/既定の強度/), {
      target: { value: "0.6" },
    });
    await fireEvent.input(within(editor).getByLabelText(/トリガーワード/), {
      target: { value: "calm sea\nsoft light" },
    });
    await fireEvent.change(within(editor).getByLabelText("対象の系統"), {
      target: { value: "anima" },
    });
    await fireEvent.submit(editor.querySelector("form")!);
    await waitFor(() => expect(rows()).toEqual(["soft_sea"]));
    expect(desk.loras[0]).toMatchObject({
      name: "soft_sea",
      strength: 0.6,
      trained_words: ["calm sea", "soft light"],
      family: "anima",
    });

    await fireEvent.click(
      within(row("soft_sea")).getByRole("button", {
        name: "「soft_sea」を消す",
      }),
    );
    const confirm = await screen.findByRole("dialog", { name: "LoRAを消す" });
    expect(confirm.textContent).toContain("ファイルも消えます");
    await waitFor(() =>
      expect(document.activeElement?.textContent?.trim()).toBe("キャンセル"),
    );
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "消す" }),
    );
    await waitFor(() => expect(rows()).toEqual([]));
    expect(desk.loras).toEqual([]);
  });

  it("keep the place of the install where no folder of models is set, and tell why", async () => {
    const desk = new FakeDesk();
    desk.installs = false;
    await opened(desk);
    await openScreen();
    expect(
      (screen.getByLabelText("CivitaiのURLかモデルID") as HTMLInputElement)
        .disabled,
    ).toBe(true);
    expect(
      (screen.getByRole("button", { name: "導入" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    expect(screen.getByRole("status").textContent).toContain("comfyui_models");
  });

  it("keep the key of Civitai in the settings, told only as kept, and let it go", async () => {
    const desk = new FakeDesk();
    await opened(desk);
    go("settings");
    const section = await screen.findByRole("region", {
      name: "CivitaiのAPIキー",
    });
    await waitFor(() => expect(section.textContent).toContain("未登録"));
    const key = within(section).getByLabelText("キー") as HTMLInputElement;
    expect(key.type).toBe("password");
    await fireEvent.input(key, { target: { value: "a-made-up-key" } });
    await fireEvent.click(
      within(section).getByRole("button", { name: "登録" }),
    );
    await waitFor(() => expect(section.textContent).toContain("登録済み"));
    expect(desk.civitaiKey).toBe(true);
    expect(key.value, "the key is not kept on the page").toBe("");
    expect(section.textContent).not.toContain("a-made-up-key");

    await fireEvent.click(
      within(section).getByRole("button", { name: "削除" }),
    );
    const confirm = await screen.findByRole("dialog", {
      name: "APIキーを削除",
    });
    await fireEvent.click(
      within(confirm).getByRole("button", { name: "削除" }),
    );
    await waitFor(() => expect(section.textContent).toContain("未登録"));
    expect(desk.civitaiKey).toBe(false);
  });

  it("of the family of the model chosen are offered by the candidates of the prompt, with their trained words, not of the negative", async () => {
    const desk = stocked();
    await drawing(desk);
    await write("sea");
    const list = await screen.findByRole("listbox");
    const options = within(list)
      .getAllByRole("option")
      .map((one) => one.textContent?.replace(/\s+/g, " ").trim());
    expect(options[0]).toBe("[LoRA] sea_view 強度 0.7 Sample Style");
    expect(options.join(" ")).not.toContain("anima_glow");
    await fireEvent.keyDown(field(), { key: "Tab" });
    expect(field().value).toBe("<lora:sea_view:0.7>, soft light, ");

    await write("sea", "ネガティブ");
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(
      document.querySelector("#negative-candidates")?.textContent ?? "",
    ).not.toContain("LoRA");
  });

  it("are put in from the panel and taken out with the trained words they came with", async () => {
    const desk = stocked();
    desk.installed(true);
    await drawing(desk);
    await write("sky, ", "プロンプト", "insertFromPaste");
    await fireEvent.click(
      screen.getAllByRole("button", { name: "分類から語を選ぶ" })[0],
    );
    const panel = await screen.findByRole("dialog", {
      name: "分類から語を選ぶ",
    });
    await fireEvent.click(within(panel).getByRole("button", { name: "LoRA" }));
    const lora = await within(panel).findByRole("button", {
      name: /sea_view/,
    });
    expect(
      [...panel.querySelectorAll("[data-word] .name")].map(
        (one) => one.textContent,
      ),
      "of the family of the model alone",
    ).toEqual(["sea_view"]);
    await fireEvent.click(lora);
    expect(field().value).toBe("sky, <lora:sea_view:0.7>, soft light, ");
    expect(lora.getAttribute("aria-pressed")).toBe("true");
    await fireEvent.click(lora);
    expect(field().value).toBe("sky, ");
    expect(lora.getAttribute("aria-pressed")).toBe("false");
  });

  it("are stepped by the keys of the weight from their own strength, and told in the text sent with why one cannot be drawn with", async () => {
    const desk = stocked();
    await drawing(desk);
    await write(
      "sky, <lora:sea_view>, <lora:anima_glow:0.5>, <lora:gone>",
      "プロンプト",
      "insertFromPaste",
    );
    field().setSelectionRange(10, 10);
    expect(
      await fireEvent.keyDown(field(), { key: "ArrowUp", ctrlKey: true }),
    ).toBe(false);
    expect(field().value).toBe(
      "sky, <lora:sea_view:0.8>, <lora:anima_glow:0.5>, <lora:gone>",
    );
    const sent = screen.getByRole("group", { name: "送る文" });
    await waitFor(() =>
      expect(sent.querySelector("[data-loras]")?.textContent).toContain(
        "sea_view 0.8",
      ),
    );
    const told = sent.querySelector("[data-loras]")?.textContent ?? "";
    expect(told).toContain("anima_glow 0.5（使えない: 別の系統）");
    expect(told).toContain("gone 1（使えない: 未導入）");
    // told while the text is folded away too
    expect(sent.querySelector("summary")?.textContent).toContain(
      "使えないLoRAがあります",
    );
    expect(
      sent.querySelector("[data-prompt=positive]")?.textContent?.trim(),
      "a LoRA is not sent as text",
    ).toBe("sky");
  });

  it("refused for a gacha are told by the prompt", async () => {
    const desk = stocked();
    desk.refusing = "LoRA `gone`: no LoRA is named so";
    await drawing(desk);
    await write("sky, <lora:gone>", "プロンプト", "insertFromPaste");
    await fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true });
    await waitFor(() =>
      expect(field().getAttribute("aria-invalid")).toBe("true"),
    );
    expect(document.getElementById("positive-error")?.textContent).toBe(
      "回せませんでした: LoRA `gone`: no LoRA is named so",
    );
    expect(screen.queryByText(/投入できませんでした/)).toBeNull();
  });

  it("can be searched on Civitai / Civitai.red, switched by version, installed in one click, and paged with cursor", async () => {
    const desk = new FakeDesk();
    desk.loraSearch = (params) => {
      if (params.get("cursor") === "page2") {
        return {
          items: [
            {
              model_id: 202,
              site: "https://civitai.red",
              name: "Second Style",
              creator: "bob",
              downloads: 500,
              versions: [
                {
                  version_id: 3001,
                  name: "v1",
                  base_model: "Illustrious",
                  family: "sdxl",
                  trained_words: ["second style"],
                  size: 50_000_000,
                  preview: null,
                  installed_state: null,
                },
              ],
            },
          ],
          next_cursor: null,
          has_key: false,
        };
      }
      return {
        items: [
          {
            model_id: 101,
            site:
              params.get("site") === "civitai.red"
                ? "https://civitai.red"
                : "https://civitai.com",
            name: "Lighthouse Brush",
            creator: "alice",
            downloads: 12345,
            versions: [
              {
                version_id: 2001,
                name: "v2",
                base_model: "Illustrious",
                family: "sdxl",
                trained_words: ["lighthouse brush"],
                size: 100_000_000,
                preview:
                  "/api/loras/search/preview?url=https%3A%2F%2Fimage.civitai.com%2Fv2.png",
                installed_state: null,
              },
              {
                version_id: 2002,
                name: "v1-anima",
                base_model: "Anima",
                family: "anima",
                trained_words: ["old brush"],
                size: 80_000_000,
                preview: null,
                installed_state: null,
              },
            ],
          },
        ],
        next_cursor: "page2",
        has_key: false,
      };
    };

    await opened(desk);
    await openScreen();

    await fireEvent.change(screen.getByLabelText("サイト"), {
      target: { value: "civitai.red" },
    });
    await fireEvent.change(screen.getByLabelText("ベースモデル"), {
      target: { value: "Illustrious" },
    });
    await fireEvent.change(screen.getByLabelText("並び順"), {
      target: { value: "Newest" },
    });
    await fireEvent.input(screen.getByLabelText("キーワード"), {
      target: { value: "lighthouse" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "検索" }));

    const list = await screen.findByRole("list", { name: "検索結果" });
    expect(desk.loraSearches[0]).toContain("site=civitai.red");
    expect(desk.loraSearches[0]).toContain("base_model=Illustrious");
    expect(desk.loraSearches[0]).toContain("sort=Newest");
    expect(desk.loraSearches[0]).toContain("q=lighthouse");

    const card = list.querySelector<HTMLElement>('[data-search-model="101"]')!;
    expect(card.textContent).toContain("Lighthouse Brush");
    expect(card.textContent).toContain("alice");
    expect(card.textContent).toContain("lighthouse brush");
    expect(card.querySelector("img")?.getAttribute("src")).toBe(
      "/api/loras/search/preview?url=https%3A%2F%2Fimage.civitai.com%2Fv2.png",
    );

    // Switching version updates displayed details and trained words.
    await fireEvent.change(
      within(card).getByLabelText("Lighthouse Brushのバージョン"),
      { target: { value: "2002" } },
    );
    expect(card.textContent).toContain("Anima");
    expect(card.textContent).toContain("old brush");
    expect(card.textContent).toContain("画像なし");

    // One-click install queues the selected version via POST /api/loras.
    await fireEvent.click(within(card).getByRole("button", { name: "導入" }));
    await waitFor(() => expect(card.textContent).toContain("取得待ち"));
    const posted = desk.sent.find(
      (one) => one.method === "POST" && one.path === "/api/loras",
    );
    expect(posted?.body).toEqual({
      source: "https://civitai.red/models/101?modelVersionId=2002",
    });

    // Cursor pagination appends more results.
    await fireEvent.click(screen.getByRole("button", { name: "もっと見る" }));
    await waitFor(() =>
      expect(
        list.querySelector('[data-search-model="202"]')?.textContent,
      ).toContain("Second Style"),
    );
    expect(desk.loraSearches[1]).toContain("cursor=page2");
    expect(screen.queryByRole("button", { name: "もっと見る" })).toBeNull();
  });

  it("shows a link to settings when search returns 401 / needs_key", async () => {
    const desk = new FakeDesk();
    desk.loraSearch = () => ({
      status: 401,
      error:
        "API キーが必要または無効です。設定画面で Civitai API キーを確認してください。",
      needs_key: true,
    });
    await opened(desk);
    await openScreen();

    await fireEvent.click(screen.getByRole("button", { name: "検索" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("API キーが必要または無効です");
    const link = within(alert).getByRole("link", {
      name: "設定画面でAPIキーを確認",
    });
    expect(link.getAttribute("href")).toBe("/settings");
    await fireEvent.click(link);
    await waitFor(() => expect(router.screen).toBe("settings"));
  });
});
