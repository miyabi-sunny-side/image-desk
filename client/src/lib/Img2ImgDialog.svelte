<script lang="ts">
  // SDXL Image-to-Image (img2img) dialog: redraws an existing finished picture with adjustable
  // denoise strength, prompt, LoRA completion, count, seed, and optional target dimensions.
  import { untrack } from "svelte";

  import {
    askImg2Img,
    finalPicture,
    type ControlNetSlot,
    type Final,
  } from "./api";
  import ControlNetPanel from "./ControlNetPanel.svelte";
  import { feed } from "./feed.svelte";
  import GuidedRange from "./GuidedRange.svelte";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import PromptField from "./PromptField.svelte";
  import { sizeOf } from "./shelf";

  let { picture, onclose }: { picture: Final; onclose: () => void } = $props();

  const DENOISE_PRESETS = [
    { label: "微調整", value: 0.4 },
    { label: "差分", value: 0.6 },
    { label: "大幅変更", value: 0.75 },
  ] as const;

  function roundTo8(n: number): number {
    return Math.min(2048, Math.max(256, Math.round(n / 8) * 8));
  }

  const sourceSize = untrack(() => sizeOf(picture));
  const initialRecipe = untrack(() =>
    picture.recipe?.family === "sdxl" ? picture.recipe : null,
  );

  const sdxl = $derived(
    models.list.filter((model) => model.family === "sdxl" && model.available),
  );

  let model = $state<string | null>(initialRecipe?.model ?? null);
  const chosen = $derived(
    sdxl.find((one) => one.id === model)?.id ?? sdxl[0]?.id ?? null,
  );

  let positive = $state(initialRecipe?.positive ?? "");
  let negative = $state(initialRecipe?.negative ?? "");
  let denoise = $state(0.6);
  let count = $state(2);
  let seedText = $state("");
  let width = $state(roundTo8(sourceSize.width));
  let height = $state(roundTo8(sourceSize.height));
  let controlnets = $state<ControlNetSlot[]>(
    (initialRecipe?.controlnets ?? []).map((slot) => ({ ...slot })),
  );

  let sending = $state(false);
  let failed = $state<string | null>(null);
  let asked = $state<string | null>(null);

  const unable = $derived(
    sdxl.length === 0 ? "差分を作れるSDXLモデルがありません。" : null,
  );
  const why = $derived(
    unable ?? (positive.trim() === "" ? "プロンプトを入力してください" : null),
  );

  async function submit() {
    if (sending || why !== null || chosen === null) {
      return;
    }
    failed = null;
    asked = null;
    sending = true;
    try {
      const seed = seedText.trim() === "" ? undefined : Number(seedText.trim());
      const activeControlnets = controlnets.filter(
        (slot) => slot.image_id > 0 && slot.controlnet !== "",
      );
      await askImg2Img({
        picture: picture.id,
        model: chosen,
        positive,
        negative,
        denoise,
        width,
        height,
        count,
        ...(seed === undefined || Number.isNaN(seed) ? {} : { seed }),
        ...(activeControlnets.length > 0
          ? { controlnets: activeControlnets }
          : {}),
      });
      asked = `頼みました（${count}枚）。結果は棚に並びます`;
      void feed.refresh();
    } catch (error) {
      failed = `頼めませんでした: ${error instanceof Error ? error.message : String(error)}`;
    } finally {
      sending = false;
    }
  }

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    void submit();
  }
</script>

<Modal title="差分を作る (img2img)" size="wide" {onclose}>
  <form id="img2img-form" class="img2img-form" {onsubmit}>
    <div class="source">
      <img
        class="thumb"
        src={picture.small ?? finalPicture(picture.id)}
        alt="元画像"
      />
      <div class="source-meta">
        <p class="source-title">元画像 #{picture.id}</p>
        <p class="source-size">{sourceSize.width} × {sourceSize.height}</p>
      </div>
    </div>

    <div class="field">
      <label class="label" for="img2img-model">モデル</label>
      <select
        id="img2img-model"
        disabled={sdxl.length === 0}
        value={chosen ?? ""}
        onchange={(event) => {
          model = (event.currentTarget as HTMLSelectElement).value;
        }}
      >
        {#each sdxl as one (one.id)}
          <option value={one.id}>{one.name}</option>
        {/each}
      </select>
    </div>

    <PromptField
      id="img2img-positive"
      label="プロンプト"
      model={chosen}
      rows={3}
      bind:value={positive}
    />

    <PromptField
      id="img2img-negative"
      label="ネガティブ"
      model={chosen}
      rows={2}
      bind:value={negative}
    />

    <GuidedRange
      id="img2img-denoise"
      label="変化の強さ (denoise)"
      value={denoise}
      min={0.05}
      max={1.0}
      step={0.05}
      recMin={0.35}
      recMax={0.75}
      presets={DENOISE_PRESETS}
      onchange={(next) => {
        denoise = next;
      }}
    />

    <div class="pair">
      <div class="field">
        <label class="label" for="img2img-count">枚数</label>
        <input
          id="img2img-count"
          type="number"
          min="1"
          max="16"
          bind:value={count}
        />
      </div>
      <div class="field">
        <label class="label" for="img2img-seed">シード（省くとランダム）</label>
        <input
          id="img2img-seed"
          type="text"
          inputmode="numeric"
          autocomplete="off"
          bind:value={seedText}
        />
      </div>
    </div>

    <details class="fold">
      <summary>詳細設定（幅・高さ）</summary>
      <div class="pair more">
        <div class="field">
          <label class="label" for="img2img-width">幅 (px, 8の倍数)</label>
          <input
            id="img2img-width"
            type="number"
            min="256"
            max="2048"
            step="8"
            bind:value={width}
          />
        </div>
        <div class="field">
          <label class="label" for="img2img-height">高さ (px, 8の倍数)</label>
          <input
            id="img2img-height"
            type="number"
            min="256"
            max="2048"
            step="8"
            bind:value={height}
          />
        </div>
      </div>
    </details>

    <ControlNetPanel bind:slots={controlnets} prefix="img2img-cn" />

    {#if why !== null}
      <p class="msg" role="status">{why}</p>
    {/if}
    {#if asked !== null}
      <p class="msg told" role="status">{asked}</p>
    {/if}
    {#if failed !== null}
      <p class="msg error" role="alert">{failed}</p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="dialog-actions">
      <button class="btn" type="button" onclick={onclose}>キャンセル</button>
      <button
        class="btn primary"
        type="submit"
        form="img2img-form"
        disabled={sending || why !== null}
        aria-busy={sending}
      >
        {#if sending}<span class="spinner" aria-hidden="true"
          ></span>{/if}差分を作る
      </button>
    </div>
  {/snippet}
</Modal>

<style lang="sass">
  .img2img-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .source
    display: flex
    align-items: center
    gap: var(--sp-3)

  .thumb
    width: 72px
    height: 72px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    object-fit: cover
    background: var(--c-wash-base)

  .source-meta
    display: flex
    flex-direction: column
    gap: 2px

  .source-title, .source-size
    margin: 0

  .source-title
    font-size: var(--fs-md)
    font-weight: 600

  .source-size
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    min-width: 0

  .pair
    display: flex
    flex-wrap: wrap
    gap: var(--sp-3)

    .field
      flex: 1 1 160px

  .more
    margin-top: var(--sp-2)

  select, input[type="number"], input[type="text"]
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:disabled
      opacity: 0.5

  .dialog-actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
