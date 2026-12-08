<script lang="ts">
  // Cards inside `EditForm`'s `[data-fill]` for SDXL `img2img` variation mode.
  import { tick } from "svelte";

  import { controlImageUrl, fetchPoses, finalSmall, type Pose } from "./api";
  import ControlNetPanel from "./ControlNetPanel.svelte";
  import { edit, EDIT_MOST } from "./edit.svelte";
  import { feed } from "./feed.svelte";
  import { fields } from "./fields.svelte";
  import GuidedRange from "./GuidedRange.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import PromptField from "./PromptField.svelte";
  import { sizeOf } from "./shelf";

  let { onpick }: { onpick: () => void } = $props();

  const DENOISE_PRESETS = [
    { label: "微調整", value: 0.4 },
    { label: "差分", value: 0.6 },
    { label: "大幅変更", value: 0.75 },
  ] as const;

  let posesOpen = $state(false);
  let poseOpener: HTMLElement | null = null;
  let savedPoses = $state<Pose[]>([]);
  let advancedOpen = $state(
    edit.img2img.width !== null ||
      edit.img2img.height !== null ||
      edit.img2img.steps !== null ||
      edit.img2img.cfg !== null,
  );
  $effect(() => {
    if (
      edit.errors.size !== undefined ||
      edit.errors.steps !== undefined ||
      edit.errors.cfg !== undefined
    ) {
      advancedOpen = true;
    }
  });

  const sdxl = $derived(edit.sdxlModels);
  const chosen = $derived(edit.sdxlModel);
  const targetId = $derived(edit.draft.inputs[0] ?? null);
  const targetPicture = $derived(
    targetId === null
      ? null
      : (feed.finals.find((one) => one.id === targetId) ?? null),
  );
  const targetSize = $derived(
    targetPicture === null ? null : sizeOf(targetPicture),
  );

  async function openPosePicker() {
    poseOpener =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    posesOpen = true;
    try {
      savedPoses = await fetchPoses();
    } catch {
      savedPoses = [];
    }
  }

  function closePosePicker() {
    const to = poseOpener;
    poseOpener = null;
    posesOpen = false;
    void tick().then(() =>
      (
        (to?.isConnected ? to : null) ??
        document.querySelector<HTMLElement>(".edit-form [data-pick]")
      )?.focus(),
    );
  }
</script>

<section class="card field">
  <label class="label" for="edit-img2img-model">モデル（SDXL）</label>
  <select
    id="edit-img2img-model"
    value={chosen?.id ?? ""}
    disabled={sdxl.length === 0}
    onchange={(e) => (edit.img2img.model = e.currentTarget.value)}
  >
    {#if chosen === null}
      <option value="" disabled>使えるSDXLモデルがありません</option>
    {/if}
    {#each sdxl as one (one.id)}
      <option value={one.id}>{one.name}</option>
    {/each}
  </select>
  {#if sdxl.length === 0}
    <p class="muted" role="status">
      差分作成には利用可能な SDXL モデルが必要です。
    </p>
  {/if}
</section>

<section class="card">
  <div class="inputs">
    <div class="head">
      <span class="label">入力の絵</span>
      <button class="btn compact" type="button" data-pick onclick={onpick}>
        {targetId !== null ? "絵を変える" : "棚から選ぶ"}
      </button>
    </div>
    {#if targetId === null}
      <p class="muted">
        右の棚の絵で <code>a</code> キーを押すか、「棚から選ぶ」で元画像を選んでください。
      </p>
    {:else}
      <div class="single-input" data-input={targetId}>
        <img
          class="checker single-thumb"
          src={finalSmall(targetId)}
          alt="選択中の絵 #{targetId}"
        />
        <div class="single-meta">
          <p class="single-title">画像 #{targetId}</p>
          {#if targetSize !== null}
            <p class="muted">{targetSize.width} × {targetSize.height}</p>
          {/if}
        </div>
        <button
          class="icon-btn"
          type="button"
          aria-label="選択中の絵を外す"
          title="外す"
          onclick={() => {
            edit.clearInputs();
            void tick().then(() =>
              document
                .querySelector<HTMLElement>(".edit-form [data-pick]")
                ?.focus(),
            );
          }}
        >
          <Icon name="x" />
        </button>
      </div>
    {/if}
  </div>
</section>

<section class="card">
  <PromptField
    id="positive"
    label="プロンプト"
    rows={3}
    bind:value={edit.img2img.positive}
    error={edit.errors.prompt}
    model={chosen?.id ?? null}
  />
  {#if edit.img2img.linkedPose !== null && edit.img2img.linkedPose.tags.trim() !== ""}
    <div class="pose-tags-bar" data-pose-tags>
      <span class="pose-tags-text">
        ポーズ補助タグ付与中: <code>{edit.img2img.linkedPose.tags}</code>
      </span>
      <label class="pose-tags-toggle">
        <input
          type="checkbox"
          checked={!edit.img2img.applyPoseTags}
          onchange={(e) => {
            edit.img2img.applyPoseTags = !(e.currentTarget as HTMLInputElement)
              .checked;
          }}
        />
        一時解除
      </label>
      <button
        type="button"
        class="btn compact"
        onclick={() => {
          edit.clearImg2ImgPose();
          void tick().then(() => fields.element("positive")?.focus());
        }}
      >
        紐付け解除
      </button>
    </div>
  {/if}
  <details class="fold" data-fold="img2img-negative">
    <summary>
      ネガティブ{#if edit.img2img.negative.trim() !== ""}<span class="filled"
          >入力あり</span
        >{/if}
    </summary>
    <PromptField
      id="negative"
      label="ネガティブ"
      quiet
      rows={2}
      bind:value={edit.img2img.negative}
      model={chosen?.id ?? null}
    />
  </details>
</section>

<section class="card">
  <GuidedRange
    id="edit-img2img-denoise"
    label="変化の強さ (denoise)"
    value={edit.img2img.denoise}
    min={0.05}
    max={1.0}
    step={0.05}
    recMin={0.35}
    recMax={0.75}
    presets={DENOISE_PRESETS}
    onchange={(next) => {
      edit.img2img.denoise = next;
    }}
  />
</section>

<section class="card">
  <ControlNetPanel
    bind:slots={edit.img2img.controlnets}
    prefix="edit-i2i-cn"
    targetWidth={edit.img2img.width ?? targetSize?.width ?? null}
    targetHeight={edit.img2img.height ?? targetSize?.height ?? null}
    onpickpose={() => void openPosePicker()}
  />
  {#if edit.errors.controlnets !== undefined}
    <p class="error" role="alert">{edit.errors.controlnets}</p>
  {/if}
</section>

<section class="card" aria-labelledby="edit-i2i-output-title">
  <h2 id="edit-i2i-output-title">出力条件</h2>
  <div class="more">
    <div class="field">
      <label class="label" for="edit-i2i-count">枚数</label>
      <input
        id="edit-i2i-count"
        type="number"
        inputmode="numeric"
        min="1"
        max={EDIT_MOST}
        bind:value={edit.img2img.count}
        aria-invalid={edit.errors.count === undefined ? undefined : "true"}
        aria-describedby={edit.errors.count === undefined
          ? undefined
          : "edit-i2i-count-error"}
      />
    </div>
    <div class="field">
      <label class="label" for="edit-i2i-seed">seed</label>
      <input
        id="edit-i2i-seed"
        type="number"
        inputmode="numeric"
        min="0"
        placeholder="自動"
        bind:value={edit.img2img.seed}
        aria-invalid={edit.errors.seed === undefined ? undefined : "true"}
        aria-describedby={edit.errors.seed === undefined
          ? undefined
          : "edit-i2i-seed-error"}
      />
    </div>
  </div>
  {#if edit.errors.count !== undefined}
    <p class="error" id="edit-i2i-count-error">{edit.errors.count}</p>
  {/if}
  {#if edit.errors.seed !== undefined}
    <p class="error" id="edit-i2i-seed-error">{edit.errors.seed}</p>
  {/if}

  <details class="fold" data-fold="img2img-advanced" bind:open={advancedOpen}>
    <summary>
      詳細条件（サイズ・ステップ数・CFG）{#if edit.img2img.width !== null || edit.img2img.height !== null || edit.img2img.steps !== null || edit.img2img.cfg !== null}<span
          class="filled">指定あり</span
        >{/if}
    </summary>
    <div class="advanced">
      <div class="more">
        <div class="field">
          <label class="label" for="edit-i2i-width">幅</label>
          <input
            id="edit-i2i-width"
            type="number"
            inputmode="numeric"
            min="256"
            max="2048"
            step="8"
            placeholder={targetSize ? String(targetSize.width) : "元画像"}
            bind:value={edit.img2img.width}
            aria-invalid={edit.errors.size === undefined ? undefined : "true"}
            aria-describedby={edit.errors.size === undefined
              ? undefined
              : "edit-i2i-size-error"}
          />
        </div>
        <div class="field">
          <label class="label" for="edit-i2i-height">高さ</label>
          <input
            id="edit-i2i-height"
            type="number"
            inputmode="numeric"
            min="256"
            max="2048"
            step="8"
            placeholder={targetSize ? String(targetSize.height) : "元画像"}
            bind:value={edit.img2img.height}
            aria-invalid={edit.errors.size === undefined ? undefined : "true"}
            aria-describedby={edit.errors.size === undefined
              ? undefined
              : "edit-i2i-size-error"}
          />
        </div>
      </div>
      {#if edit.errors.size !== undefined}
        <p class="error" id="edit-i2i-size-error">{edit.errors.size}</p>
      {/if}

      <div class="more">
        <div class="field">
          <label class="label" for="edit-i2i-steps">ステップ数</label>
          <input
            id="edit-i2i-steps"
            type="number"
            inputmode="numeric"
            min="1"
            max="150"
            step="1"
            placeholder={chosen
              ? `${chosen.recommended.steps}（推奨）`
              : "推奨値"}
            bind:value={edit.img2img.steps}
            aria-invalid={edit.errors.steps === undefined ? undefined : "true"}
            aria-describedby={edit.errors.steps === undefined
              ? undefined
              : "edit-i2i-steps-error"}
          />
        </div>
        <div class="field">
          <label class="label" for="edit-i2i-cfg">CFG</label>
          <input
            id="edit-i2i-cfg"
            type="number"
            inputmode="decimal"
            min="1"
            max="30"
            step="0.5"
            placeholder={chosen
              ? `${chosen.recommended.cfg}（推奨）`
              : "推奨値"}
            bind:value={edit.img2img.cfg}
            aria-invalid={edit.errors.cfg === undefined ? undefined : "true"}
            aria-describedby={edit.errors.cfg === undefined
              ? undefined
              : "edit-i2i-cfg-error"}
          />
        </div>
      </div>
      {#if edit.errors.steps !== undefined}
        <p class="error" id="edit-i2i-steps-error">{edit.errors.steps}</p>
      {/if}
      {#if edit.errors.cfg !== undefined}
        <p class="error" id="edit-i2i-cfg-error">{edit.errors.cfg}</p>
      {/if}
    </div>
  </details>
</section>

{#if posesOpen}
  <Modal title="保存済みポーズから選ぶ" onclose={closePosePicker}>
    {#if savedPoses.length === 0}
      <p class="muted">
        保存済みのポーズがありません。左メニューの「ポーズ」から作成・取り込みできます。
      </p>
    {:else}
      <ul class="pose-pick-list">
        {#each savedPoses as p (p.id)}
          {@const thumb = p.preview_image ?? p.openpose_image ?? p.depth_image}
          <li>
            <button
              type="button"
              class="pose-pick-btn"
              onclick={() => {
                edit.applyImg2ImgPose(p);
                closePosePicker();
              }}
            >
              {#if thumb !== null}
                <img src={controlImageUrl(thumb)} alt={p.name} />
              {:else}
                <span class="empty-thumb">3D</span>
              {/if}
              <span class="pose-pick-meta">
                <strong>{p.name}</strong>
                {#if p.tags.trim() !== ""}
                  <small>{p.tags}</small>
                {/if}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </Modal>
{/if}

<style lang="sass">
  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  select, input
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

  .muted
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .inputs
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

  .head
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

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

  .more
    display: flex
    gap: var(--sp-2)

    .field
      flex: 1
      min-width: 0

  .advanced
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .filled
    margin-left: auto
    color: var(--c-accent-text)
    font-size: var(--fs-xs)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .pose-tags-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    font-size: var(--fs-xs)

  .pose-tags-text
    flex: 1 1 180px
    min-width: 0

    code
      color: var(--c-accent-text)

  .pose-tags-toggle
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    cursor: pointer

  .pose-pick-list
    list-style: none
    margin: 0
    padding: 0
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .pose-pick-btn
    display: flex
    align-items: center
    gap: var(--sp-2)
    width: 100%
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    text-align: left
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    img, .empty-thumb
      width: 48px
      height: 48px
      border-radius: var(--radius-sm)
      object-fit: cover
      background: var(--c-input)
      display: flex
      align-items: center
      justify-content: center
      flex-shrink: 0

  .pose-pick-meta
    display: flex
    flex-direction: column
    gap: 2px
    min-width: 0

    small
      color: var(--c-muted)
      font-size: var(--fs-xs)
</style>
