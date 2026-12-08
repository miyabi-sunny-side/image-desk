<script lang="ts">
  // Cards inside `EditForm`'s `[data-fill]` for `cutout`, `upscale`, `turnaround`, and `inpaint` modes.
  import { tick } from "svelte";

  import { finalSmall, type CutoutBackground } from "./api";
  import { edit, EDIT_MOST } from "./edit.svelte";
  import { feed } from "./feed.svelte";
  import GuidedRange from "./GuidedRange.svelte";
  import Icon from "./Icon.svelte";
  import { models } from "./models.svelte";
  import { sizeOf } from "./shelf";
  import { toolByKind, toolFor, unusable } from "./tools";

  let { onpick }: { onpick: () => void } = $props();

  const BACKGROUNDS: readonly { id: CutoutBackground; label: string }[] = [
    { id: "transparent", label: "透過 PNG" },
    { id: "white", label: "白" },
    { id: "black", label: "黒" },
    { id: "green", label: "グリーン" },
  ];

  const CREATIVITY_PRESETS = [
    { label: "忠実", value: 1 },
    { label: "標準", value: 4 },
    { label: "高精細", value: 7 },
  ] as const;

  const FRAME_PRESETS = [
    { count: 8, label: "8枚（45°）" },
    { count: 12, label: "12枚（30°）" },
    { count: 16, label: "16枚（22.5°）" },
  ] as const;

  const cutoutTools = $derived(
    models.tools.filter((tool) => tool.does === "cutout"),
  );
  const cutoutTool = $derived(
    (edit.cutout.tool !== null
      ? cutoutTools.find((t) => t.id === edit.cutout.tool)
      : undefined) ?? toolFor(models.tools, "cutout"),
  );
  const cutoutWhy = $derived(unusable(cutoutTool));

  const upscaleTools = $derived(
    models.tools.filter((tool) => tool.does === "upscale"),
  );
  const upscaleTool = $derived(
    (edit.upscale.tool !== null
      ? upscaleTools.find((t) => t.id === edit.upscale.tool)
      : undefined) ?? toolFor(models.tools, "upscale"),
  );
  const upscaleWhy = $derived(unusable(upscaleTool));

  const turnaroundTool = $derived(
    toolByKind(models.tools, "minimini-h3-turnaround"),
  );
  const turnaroundWhy = $derived(unusable(turnaroundTool));
  const ben3Ready = $derived(
    models.tools.some((t) => t.kind === "ben3" && t.available),
  );
  const vggtReady = $derived(
    models.tools.some((t) => t.kind === "vggt-geometry" && t.available),
  );

  const firstPicture = $derived(
    edit.draft.inputs.length > 0
      ? (feed.finals.find((one) => one.id === edit.draft.inputs[0]) ?? null)
      : null,
  );
  const firstSize = $derived(
    firstPicture === null ? null : sizeOf(firstPicture),
  );
  const scaledSize = $derived(
    firstSize === null
      ? null
      : {
          width: firstSize.width * edit.upscale.scale,
          height: firstSize.height * edit.upscale.scale,
        },
  );
  const scaleTooLarge = $derived(
    scaledSize !== null &&
      (scaledSize.width > 8192 ||
        scaledSize.height > 8192 ||
        scaledSize.width * scaledSize.height > 40_000_000),
  );

  async function focusPick() {
    await tick();
    document.querySelector<HTMLElement>(".edit-form [data-pick]")?.focus();
  }

  async function removeToolChip(index: number) {
    edit.remove(index);
    await tick();
    const btns = document.querySelectorAll<HTMLElement>(
      ".edit-form [data-remove-chip]",
    );
    (
      btns[Math.min(index, btns.length - 1)] ??
      document.querySelector<HTMLElement>(".edit-form [data-pick]")
    )?.focus();
  }
</script>

{#if edit.mode === "cutout"}
  <section class="card field">
    <div class="head">
      <h2 class="label">背景透過（BEN3）</h2>
      <span class="badge" class:ready={cutoutWhy === null}>
        {cutoutTool?.name ?? "BEN3"}
      </span>
    </div>
    {#if cutoutTools.length > 1}
      <label class="label" for="cutout-tool">使う道具</label>
      <select
        id="cutout-tool"
        value={cutoutTool?.id ?? ""}
        onchange={(e) => (edit.cutout.tool = e.currentTarget.value)}
      >
        {#each cutoutTools as one (one.id)}
          <option value={one.id} disabled={!one.available}>
            {one.name}{one.available ? "" : "（未導入）"}
          </option>
        {/each}
      </select>
    {/if}
    {#if cutoutWhy !== null}
      <p class="muted" role="status">
        {cutoutWhy}。カタログと ComfyUI に BEN3
        モデル・ノードがあると切り抜けます。
      </p>
    {:else}
      <p class="muted">
        人物や被写体の輪郭を自動検出し、背景を透過または単色にします。
      </p>
    {/if}
  </section>
{:else if edit.mode === "upscale"}
  <section class="card field">
    <div class="head">
      <h2 class="label">高解像度化（ImageSR）</h2>
      <span class="badge" class:ready={upscaleWhy === null}>
        {upscaleTool?.name ?? "Kandinsky ImageSR"}
      </span>
    </div>
    {#if upscaleTools.length > 1}
      <label class="label" for="upscale-tool">使う道具</label>
      <select
        id="upscale-tool"
        value={upscaleTool?.id ?? ""}
        onchange={(e) => (edit.upscale.tool = e.currentTarget.value)}
      >
        {#each upscaleTools as one (one.id)}
          <option value={one.id} disabled={!one.available}>
            {one.name}{one.available ? "" : "（未導入）"}
          </option>
        {/each}
      </select>
    {/if}
    {#if upscaleWhy !== null}
      <p class="muted" role="status">
        {upscaleWhy}。カタログと ComfyUI に Kandinsky ImageSR
        があると拡大できます。
      </p>
    {:else}
      <p class="muted">
        透過 PNG のアルファも保ったまま、2倍または4倍の解像度へ引き上げます。
      </p>
    {/if}
  </section>
{:else if edit.mode === "turnaround"}
  <section class="card field">
    <div class="head">
      <h2 class="label">360°回転（別角度フレーム生成）</h2>
      <span class="badge" class:ready={turnaroundWhy === null}>
        {turnaroundTool?.name ?? "MiniMini-H3 360"}
      </span>
    </div>
    {#if turnaroundWhy !== null}
      <p class="muted" role="status">
        {turnaroundWhy}。MiniMini-H3 360
        を導入すると、1枚の絵から360°一周動画と各角度の静止画を作れます。
      </p>
    {:else}
      <p class="muted">
        1枚の絵から360°回転動画と指定枚数の角度フレームを切り出します。任意の角度をそのまま棚へ保存できます。
      </p>
    {/if}
  </section>
{:else if edit.mode === "inpaint"}
  <section class="card field">
    <div class="head">
      <h2 class="label">部分修正（マスク描き直し）</h2>
      <span
        class="badge"
        class:ready={models.inpaint && edit.sdxlModels.length > 0}
      >
        SDXL Inpaint
      </span>
    </div>
    {#if !models.inpaint}
      <p class="muted" role="status">
        ComfyUIに描き直しのノードがありません（ComfyUI-Inpaint-CropAndStitch）。
      </p>
    {:else if edit.sdxlModels.length === 0}
      <p class="muted" role="status">
        部分修正に使えるSDXLモデルがありません。
      </p>
    {:else}
      <p class="muted">
        選んだ絵の上で直したい箇所だけを筆で塗り、SDXLモデルで自然に描き直します。
      </p>
    {/if}
  </section>
{/if}

<section class="card">
  <div class="inputs">
    <div class="head">
      <span class="label">
        入力の絵
        {#if edit.mode === "cutout" || edit.mode === "upscale"}
          <span class="count">{edit.draft.inputs.length}/{EDIT_MOST}</span>
        {/if}
      </span>
      <span class="head-actions">
        <button class="btn compact" type="button" data-pick onclick={onpick}>
          {edit.activeLimit === 1 && edit.draft.inputs.length > 0
            ? "絵を変える"
            : "棚から選ぶ"}
        </button>
        {#if edit.activeLimit > 1 && edit.draft.inputs.length > 1}
          <button
            class="btn compact"
            type="button"
            onclick={() => {
              edit.clearInputs();
              void focusPick();
            }}
          >
            クリア
          </button>
        {/if}
      </span>
    </div>

    {#if edit.draft.inputs.length === 0}
      <p class="muted">
        右の棚の絵で <code>a</code> キーを押すか、「棚から選ぶ」で加工する絵を入れてください。
      </p>
    {:else if edit.activeLimit === 1}
      {@const targetId = edit.draft.inputs[0]}
      <div class="single-input" data-input={targetId}>
        <img
          class="checker single-thumb"
          src={finalSmall(targetId)}
          alt="選択中の絵 #{targetId}"
        />
        <div class="single-meta">
          <p class="single-title">画像 #{targetId}</p>
          {#if firstSize !== null}
            <p class="muted">{firstSize.width} × {firstSize.height}</p>
          {/if}
        </div>
        <button
          class="icon-btn"
          type="button"
          aria-label="選択中の絵を外す"
          title="外す"
          onclick={() => {
            edit.clearInputs();
            void focusPick();
          }}
        >
          <Icon name="x" />
        </button>
      </div>
    {:else}
      <ol class="chips">
        {#each edit.draft.inputs as input, index (input)}
          {@const n = index + 1}
          <li data-input={input}>
            <span class="picture">
              <span class="number" aria-hidden="true">{n}</span>
              <img
                class="checker"
                src={finalSmall(input)}
                alt="{n}枚目の絵"
                loading="lazy"
              />
            </span>
            <span class="actions">
              <span class="pic-id">#{input}</span>
              <button
                class="icon-btn"
                type="button"
                data-remove-chip
                aria-label="{n}枚目を外す"
                title="外す"
                onclick={() => void removeToolChip(index)}
              >
                <Icon name="x" />
              </button>
            </span>
          </li>
        {/each}
      </ol>
    {/if}

    {#if edit.note !== null}
      <p class="note" role="status">{edit.note}</p>
    {/if}
  </div>
</section>

{#if edit.mode === "cutout"}
  <section class="card" aria-labelledby="cutout-bg-title">
    <h2 id="cutout-bg-title">切り抜き後の背景</h2>
    <div class="pills" role="group" aria-label="切り抜き後の背景">
      {#each BACKGROUNDS as bg (bg.id)}
        <button
          type="button"
          class="pill"
          aria-pressed={edit.cutout.background === bg.id}
          onclick={() => (edit.cutout.background = bg.id)}
        >
          {bg.label}
        </button>
      {/each}
    </div>
  </section>
{:else if edit.mode === "upscale"}
  <section class="card" aria-labelledby="upscale-opts-title">
    <h2 id="upscale-opts-title">高解像度設定</h2>
    <div class="field">
      <span class="label">拡大倍率</span>
      <div class="pills" role="group" aria-label="拡大倍率">
        {#each [2, 4] as const as scale (scale)}
          <button
            type="button"
            class="pill"
            aria-pressed={edit.upscale.scale === scale}
            onclick={() => (edit.upscale.scale = scale)}
          >
            {scale}倍
          </button>
        {/each}
      </div>
      {#if firstSize !== null && scaledSize !== null}
        <p class="muted" class:warn={scaleTooLarge}>
          1枚目の出力サイズ: {firstSize.width}×{firstSize.height} → {scaledSize.width}×{scaledSize.height}
          {#if scaleTooLarge}（上限 8192px / 4000万画素を超えます）{/if}
        </p>
      {/if}
    </div>

    <GuidedRange
      id="upscale-creativity"
      label="描き込みの強さ (creativity)"
      value={edit.upscale.creativity}
      min={0}
      max={8}
      step={1}
      recMin={2}
      recMax={6}
      presets={CREATIVITY_PRESETS}
      onchange={(next) => {
        edit.upscale.creativity = Math.round(next);
      }}
    />
  </section>
{:else if edit.mode === "turnaround"}
  <section class="card" aria-labelledby="ta-opts-title">
    <h2 id="ta-opts-title">回転・切り出し設定</h2>
    <div class="field">
      <span class="label">別角度の切り出し枚数</span>
      <div class="pills" role="group" aria-label="切り出し枚数プリセット">
        {#each FRAME_PRESETS as preset (preset.count)}
          <button
            type="button"
            class="pill"
            aria-pressed={edit.turnaround.frameCount === preset.count}
            onclick={() => (edit.turnaround.frameCount = preset.count)}
          >
            {preset.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="more">
      <div class="field">
        <label class="label" for="ta-frame-count">枚数（8〜16）</label>
        <input
          id="ta-frame-count"
          type="number"
          inputmode="numeric"
          min="8"
          max="16"
          step="1"
          bind:value={edit.turnaround.frameCount}
          aria-invalid={edit.errors.count === undefined ? undefined : "true"}
          aria-describedby={edit.errors.count === undefined
            ? undefined
            : "ta-count-error"}
        />
      </div>
      <div class="field">
        <label class="label" for="ta-seed">seed</label>
        <input
          id="ta-seed"
          type="number"
          inputmode="numeric"
          min="0"
          step="1"
          placeholder="自動"
          bind:value={edit.turnaround.seed}
          aria-invalid={edit.errors.seed === undefined ? undefined : "true"}
          aria-describedby={edit.errors.seed === undefined
            ? undefined
            : "ta-seed-error"}
        />
      </div>
    </div>
    {#if edit.errors.count !== undefined}
      <p class="error" id="ta-count-error">{edit.errors.count}</p>
    {/if}
    {#if edit.errors.seed !== undefined}
      <p class="error" id="ta-seed-error">{edit.errors.seed}</p>
    {/if}

    <label class="check-row" class:disabled={!ben3Ready}>
      <input
        type="checkbox"
        disabled={!ben3Ready}
        bind:checked={edit.turnaround.cutout}
      />
      <span>
        BEN3 で事前に背景を切り抜く{ben3Ready ? "" : "（BEN3 未導入）"}
      </span>
    </label>

    <label class="check-row" class:disabled={!vggtReady}>
      <input
        type="checkbox"
        disabled={!vggtReady}
        bind:checked={edit.turnaround.runVggt}
      />
      <span>
        完了後に VGGT カメラ推定を自動実行する{vggtReady
          ? ""
          : "（VGGT 未導入）"}
      </span>
    </label>
  </section>
{/if}

<style lang="sass">
  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    margin: 0
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  select, input[type="number"]
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:disabled
      opacity: 0.5

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  .head
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .head-actions
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .badge
    padding: 2px var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: var(--fs-xs)

    &.ready
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-text)

  .muted
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

    &.warn
      color: var(--c-danger)

  .inputs
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

  .count
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .single-input
    display: flex
    align-items: center
    gap: var(--sp-3)
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)

  .single-thumb
    display: block
    width: 72px
    height: 72px
    flex-shrink: 0
    object-fit: cover
    border-radius: var(--radius-sm)

  .single-meta
    display: flex
    flex: 1
    flex-direction: column
    gap: 2px
    min-width: 0

  .single-title
    margin: 0
    font-size: var(--fs-sm)
    font-weight: 600

  .chips
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

    li
      display: flex
      flex-direction: column
      gap: 2px
      padding: var(--sp-1)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)

  .picture
    position: relative
    border-radius: var(--radius-sm)

    img
      display: block
      width: 96px
      height: 64px
      object-fit: cover
      border-radius: var(--radius-sm)

  .number
    position: absolute
    top: 2px
    left: 2px
    min-width: 20px
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600
    text-align: center

  .actions
    display: flex
    align-items: center
    justify-content: space-between

    .icon-btn
      width: 28px
      height: 28px

      :global(.icon)
        width: 16px
        height: 16px

  .pic-id
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .pills
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .more
    display: flex
    gap: var(--sp-2)

    .field
      flex: 1
      min-width: 0

  .check-row
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-height: 32px
    font-size: var(--fs-sm)

    &.disabled
      opacity: 0.6

  .note
    margin: 0
    color: var(--c-on-surface)
    font-size: var(--fs-sm)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
