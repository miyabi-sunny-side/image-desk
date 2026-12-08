<script lang="ts" module>
  import type { ControlNetSlot } from "./api";
  import { SEED_MAX } from "./form";

  export interface Img2ImgInitial {
    model?: string;
    positive?: string;
    negative?: string;
    denoise?: number;
    count?: number;
    width?: number;
    height?: number;
    steps?: number;
    cfg?: number;
    controlnets?: ControlNetSlot[];
  }

  /** Validates the seed text field against the desk's integer range for `count` outputs. */
  export function validateImg2ImgSeed(
    text: string,
    count: number,
  ): { seed?: number; error: string | null } {
    const trimmed = text.trim();
    if (trimmed === "") {
      return { seed: undefined, error: null };
    }
    const safeCount =
      Number.isInteger(count) && count >= 1 && count <= 16 ? count : 1;
    const seedMax = SEED_MAX - (safeCount - 1);
    if (!/^\d+$/.test(trimmed)) {
      return { error: `seed は 0〜${seedMax} の整数にしてください` };
    }
    const parsed = Number(trimmed);
    if (!Number.isSafeInteger(parsed) || parsed < 0 || parsed > seedMax) {
      return { error: `seed は 0〜${seedMax} の整数にしてください` };
    }
    return { seed: parsed, error: null };
  }
</script>

<script lang="ts">
  // SDXL Image-to-Image (img2img) dialog: redraws an existing finished picture with adjustable
  // denoise strength, prompt, LoRA completion, count, seed, ControlNet/pose selection, and
  // optional target dimensions.
  import { untrack } from "svelte";

  import {
    askImg2Img,
    fetchPoses,
    finalPicture,
    type Final,
    type Pose,
  } from "./api";
  import ControlNetPanel, {
    poseControlNetSlots,
  } from "./ControlNetPanel.svelte";
  import { feed } from "./feed.svelte";
  import GuidedRange from "./GuidedRange.svelte";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import PromptField from "./PromptField.svelte";
  import { sizeOf } from "./shelf";

  let {
    picture,
    initial,
    onclose,
  }: {
    picture: Final;
    initial?: Img2ImgInitial;
    onclose: () => void;
  } = $props();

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
  const seedInit = untrack(() => initial);

  const sdxl = $derived(
    models.list.filter((model) => model.family === "sdxl" && model.available),
  );

  let model = $state<string | null>(
    seedInit?.model ?? initialRecipe?.model ?? null,
  );
  const chosen = $derived(
    sdxl.find((one) => one.id === model)?.id ?? sdxl[0]?.id ?? null,
  );

  let positive = $state(seedInit?.positive ?? initialRecipe?.positive ?? "");
  let negative = $state(seedInit?.negative ?? initialRecipe?.negative ?? "");
  let denoise = $state(seedInit?.denoise ?? 0.6);
  let count = $state(seedInit?.count ?? 2);
  let seedText = $state("");
  let width = $state(roundTo8(seedInit?.width ?? sourceSize.width));
  let height = $state(roundTo8(seedInit?.height ?? sourceSize.height));
  let steps = $state<number | null>(seedInit?.steps ?? null);
  let cfg = $state<number | null>(seedInit?.cfg ?? null);
  let controlnets = $state<ControlNetSlot[]>(
    (seedInit?.controlnets ?? initialRecipe?.controlnets ?? []).map((slot) => ({
      ...slot,
    })),
  );

  let posesOpen = $state(false);
  let savedPoses = $state<Pose[]>([]);
  let linkedPose = $state<Pose | null>(null);
  let poseId = $state<number | null>(null);
  let applyPoseTags = $state(true);

  let holder = $state<HTMLElement | undefined>();
  let sending = $state(false);
  let failed = $state<string | null>(null);
  let asked = $state<string | null>(null);

  const countError = $derived(
    Number.isInteger(count) && count >= 1 && count <= 16
      ? null
      : "枚数は 1〜16 の整数にしてください",
  );
  const sizeError = $derived(
    Number.isInteger(width) &&
      width >= 256 &&
      width <= 2048 &&
      width % 8 === 0 &&
      Number.isInteger(height) &&
      height >= 256 &&
      height <= 2048 &&
      height % 8 === 0
      ? null
      : "幅と高さは 256〜2048 の 8 の倍数にしてください",
  );
  const seedCheck = $derived(validateImg2ImgSeed(seedText, count));
  const controlnetError = $derived(
    controlnets.some((slot) => slot.image_id <= 0 || slot.controlnet === "")
      ? "制御画像が未選択の ControlNet スロットがあります（画像を選ぶかスロットを削除してください）"
      : null,
  );

  const stepsError = $derived(
    steps === null || (Number.isInteger(steps) && steps >= 1 && steps <= 150)
      ? null
      : "ステップ数は 1〜150 の整数にしてください",
  );
  const cfgError = $derived(
    cfg === null || (Number.isFinite(cfg) && cfg >= 1 && cfg <= 30)
      ? null
      : "CFG は 1〜30 の範囲にしてください",
  );
  const unable = $derived(
    sdxl.length === 0 ? "差分を作れるSDXLモデルがありません。" : null,
  );
  const why = $derived(
    unable ??
      (positive.trim() === "" ? "プロンプトを入力してください" : null) ??
      countError ??
      seedCheck.error ??
      sizeError ??
      stepsError ??
      cfgError ??
      controlnetError,
  );

  async function openPosePicker() {
    posesOpen = true;
    try {
      savedPoses = await fetchPoses();
    } catch {
      savedPoses = [];
    }
  }

  function pickSavedPose(pose: Pose) {
    controlnets = poseControlNetSlots(pose, models.controlnets);
    poseId = pose.id;
    applyPoseTags = true;
    linkedPose = pose;
    posesOpen = false;
  }

  function clearPose() {
    poseId = null;
    applyPoseTags = true;
    linkedPose = null;
  }

  async function submit() {
    if (sending || why !== null || chosen === null) {
      return;
    }
    failed = null;
    asked = null;
    sending = true;
    try {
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
        ...(seedCheck.seed === undefined ? {} : { seed: seedCheck.seed }),
        ...(steps === null ? {} : { steps }),
        ...(cfg === null ? {} : { cfg }),
        ...(activeControlnets.length > 0
          ? { controlnets: activeControlnets }
          : {}),
        ...(poseId !== null
          ? { pose_id: poseId, apply_pose_tags: applyPoseTags }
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

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing || event.defaultPrevented) {
      return;
    }
    const open = document.querySelectorAll('[aria-modal="true"]');
    if (holder == null || open[open.length - 1]?.contains(holder) !== true) {
      return;
    }
    if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
      event.preventDefault();
      void submit();
    }
  }
</script>

<svelte:window {onkeydown} />

<Modal title="差分を作る (img2img)" size="wide" {onclose}>
  <form
    id="img2img-form"
    class="img2img-form"
    novalidate
    bind:this={holder}
    {onsubmit}
  >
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

    {#if linkedPose !== null && linkedPose.tags.trim() !== ""}
      <div class="pose-tags-bar" data-pose-tags>
        <span class="pose-tags-text">
          ポーズ補助タグ付与中: <code>{linkedPose.tags}</code>
        </span>
        <label class="pose-tags-toggle">
          <input
            type="checkbox"
            checked={!applyPoseTags}
            onchange={(e) => {
              applyPoseTags = !(e.currentTarget as HTMLInputElement).checked;
            }}
          />
          一時解除
        </label>
        <button type="button" class="btn compact" onclick={clearPose}>
          紐付け解除
        </button>
      </div>
    {/if}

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
          aria-invalid={countError === null ? undefined : "true"}
          aria-describedby={countError === null
            ? undefined
            : "img2img-count-error"}
          bind:value={count}
        />
        {#if countError !== null}
          <p class="field-error" id="img2img-count-error" role="alert">
            {countError}
          </p>
        {/if}
      </div>
      <div class="field">
        <label class="label" for="img2img-seed">シード（省くとランダム）</label>
        <input
          id="img2img-seed"
          type="text"
          inputmode="numeric"
          autocomplete="off"
          aria-invalid={seedCheck.error === null ? undefined : "true"}
          aria-describedby={seedCheck.error === null
            ? undefined
            : "img2img-seed-error"}
          bind:value={seedText}
        />
        {#if seedCheck.error !== null}
          <p class="field-error" id="img2img-seed-error" role="alert">
            {seedCheck.error}
          </p>
        {/if}
      </div>
    </div>

    <details class="fold">
      <summary>詳細設定（幅・高さ・ステップ数・CFG）</summary>
      <div class="pair more">
        <div class="field">
          <label class="label" for="img2img-width">幅 (px, 8の倍数)</label>
          <input
            id="img2img-width"
            type="number"
            min="256"
            max="2048"
            step="8"
            aria-invalid={sizeError === null ? undefined : "true"}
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
            aria-invalid={sizeError === null ? undefined : "true"}
            bind:value={height}
          />
        </div>
      </div>
      {#if sizeError !== null}
        <p class="field-error" role="alert">{sizeError}</p>
      {/if}
      <div class="pair more">
        <div class="field">
          <label class="label" for="img2img-steps">ステップ数</label>
          <input
            id="img2img-steps"
            type="number"
            min="1"
            max="150"
            step="1"
            placeholder="推奨値"
            aria-invalid={stepsError === null ? undefined : "true"}
            bind:value={steps}
          />
        </div>
        <div class="field">
          <label class="label" for="img2img-cfg">CFG</label>
          <input
            id="img2img-cfg"
            type="number"
            min="1"
            max="30"
            step="0.5"
            placeholder="推奨値"
            aria-invalid={cfgError === null ? undefined : "true"}
            bind:value={cfg}
          />
        </div>
      </div>
      {#if stepsError !== null}
        <p class="field-error" role="alert">{stepsError}</p>
      {/if}
      {#if cfgError !== null}
        <p class="field-error" role="alert">{cfgError}</p>
      {/if}
    </details>

    <ControlNetPanel
      bind:slots={controlnets}
      prefix="img2img-cn"
      targetWidth={width}
      targetHeight={height}
      onpickpose={() => void openPosePicker()}
    />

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

{#if posesOpen}
  <Modal title="保存済みポーズから選ぶ" onclose={() => (posesOpen = false)}>
    {#if savedPoses.length === 0}
      <p class="pose-empty">保存済みポーズはありません。</p>
    {:else}
      <ul class="pose-pick-list">
        {#each savedPoses as pose (pose.id)}
          <li>
            <button
              type="button"
              class="btn pose-pick-btn"
              onclick={() => pickSavedPose(pose)}
            >
              <span class="pose-pick-name">{pose.name}</span>
              {#if pose.tags.trim() !== ""}
                <span class="pose-pick-tags">{pose.tags}</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </Modal>
{/if}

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

  .field-error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-xs)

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

  input[type="number"], input[type="text"]
    &[aria-invalid="true"]
      border-color: var(--c-danger)

  .dialog-actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)

  .pose-tags-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-2)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    background: var(--c-accent-subtle)
    font-size: var(--fs-xs)

  .pose-tags-text
    flex: 1 1 180px
    color: var(--c-on-surface)
    overflow-wrap: anywhere

  .pose-tags-toggle
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    color: var(--c-on-surface)

  .pose-empty
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .pose-pick-list
    list-style: none
    margin: 0
    padding: 0
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .pose-pick-btn
    width: 100%
    display: flex
    flex-direction: column
    align-items: flex-start
    gap: 2px
    text-align: left

  .pose-pick-name
    font-weight: 600

  .pose-pick-tags
    color: var(--c-muted)
    font-size: var(--fs-xs)
</style>
