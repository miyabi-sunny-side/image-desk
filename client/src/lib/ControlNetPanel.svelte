<script lang="ts" module>
  import type {
    ControlNetModel,
    ControlNetSlot,
    ControlNetType,
    Pose,
  } from "./api";
  import type { RangePreset } from "./GuidedRange.svelte";

  export const MAX_CONTROLNET_SLOTS = 4;
  export const CONTROL_ASPECT_THRESHOLD = 1.25;

  export const CONTROLNET_TYPE_LABELS: Record<ControlNetType, string> = {
    openpose: "OpenPose",
    depth: "Depth",
    normal: "Normal",
    canny: "Canny",
    lineart: "Lineart",
    tile: "Tile",
    softedge: "Softedge",
  };

  export interface StrengthGuide {
    initial: number;
    recMin: number;
    recMax: number;
    presets: readonly RangePreset[];
  }

  export function strengthGuide(mode: ControlNetType): StrengthGuide {
    if (mode === "openpose") {
      return {
        initial: 0.9,
        recMin: 0.7,
        recMax: 1.0,
        presets: [
          { label: "弱め", value: 0.7 },
          { label: "標準", value: 0.9 },
          { label: "強め", value: 1.0 },
        ],
      };
    }
    if (mode === "depth") {
      return {
        initial: 0.65,
        recMin: 0.5,
        recMax: 0.75,
        presets: [
          { label: "弱め", value: 0.5 },
          { label: "標準", value: 0.65 },
          { label: "強め", value: 0.75 },
        ],
      };
    }
    return {
      initial: 0.75,
      recMin: 0.5,
      recMax: 0.85,
      presets: [
        { label: "弱め", value: 0.5 },
        { label: "標準", value: 0.75 },
        { label: "強め", value: 0.85 },
      ],
    };
  }

  export const END_PERCENT_REC_MIN = 0.5;
  export const END_PERCENT_REC_MAX = 1.0;

  export const END_PERCENT_PRESETS: readonly RangePreset[] = [
    { label: "序盤のみ", value: 0.5 },
    { label: "標準", value: 0.8 },
    { label: "最後まで", value: 1.0 },
  ];

  /** Picks the next `(controlnet, mode)` pair for a newly added slot, scanning all installed
   * models so multi-single-model setups pick an unused mode on the second model too. */
  export function pickNextControlNet(
    installed: readonly ControlNetModel[],
    existing: readonly ControlNetSlot[],
  ): { controlnet: string; mode: ControlNetType } | null {
    if (installed.length === 0) {
      return null;
    }
    const usedModes = new Set(existing.map((s) => s.mode));
    for (const cn of installed) {
      const unused = cn.types.find((t) => !usedModes.has(t));
      if (unused !== undefined) {
        return { controlnet: cn.id, mode: unused };
      }
    }
    const first = installed[0];
    return { controlnet: first.id, mode: first.types[0] };
  }

  /** Builds ControlNet slots from a saved 3D pose using available SDXL ControlNet models. */
  export function poseControlNetSlots(
    pose: Pose,
    controlnets: readonly ControlNetModel[],
  ): ControlNetSlot[] {
    const availableCns = controlnets.filter(
      (cn) => cn.family === "sdxl" && cn.available,
    );
    const pickCn = (mode: "openpose" | "depth" | "normal") =>
      availableCns.find((cn) => cn.types.includes(mode));

    const slots: ControlNetSlot[] = [];
    if (pose.openpose_image !== null) {
      const cn = pickCn("openpose");
      if (cn !== undefined) {
        slots.push({
          controlnet: cn.id,
          mode: "openpose",
          image_id: pose.openpose_image,
          strength: 0.9,
          start_percent: 0.0,
          end_percent: 0.8,
        });
      }
    }
    if (pose.depth_image !== null) {
      const cn = pickCn("depth");
      if (cn !== undefined) {
        slots.push({
          controlnet: cn.id,
          mode: "depth",
          image_id: pose.depth_image,
          strength: 0.65,
          start_percent: 0.0,
          end_percent: 0.8,
        });
      }
    }
    if (slots.length === 0 && pose.normal_image !== null) {
      const cn = pickCn("normal");
      if (cn !== undefined) {
        slots.push({
          controlnet: cn.id,
          mode: "normal",
          image_id: pose.normal_image,
          strength: 0.75,
          start_percent: 0.0,
          end_percent: 0.8,
        });
      }
    }
    return slots;
  }

  /** Whether a control image aspect ratio diverges from the target output size by > 25%. */
  export function controlAspectMismatch(
    imgW: number,
    imgH: number,
    targetW: number | null | undefined,
    targetH: number | null | undefined,
  ): boolean {
    if (
      imgW <= 0 ||
      imgH <= 0 ||
      targetW === null ||
      targetW === undefined ||
      targetH === null ||
      targetH === undefined ||
      targetW <= 0 ||
      targetH <= 0
    ) {
      return false;
    }
    const imgRatio = imgW / imgH;
    const outRatio = targetW / targetH;
    return (
      Math.max(imgRatio / outRatio, outRatio / imgRatio) >
      CONTROL_ASPECT_THRESHOLD
    );
  }
</script>

<script lang="ts">
  import { untrack } from "svelte";

  import { controlImageUrl, uploadControlImage } from "./api";
  import GuidedRange from "./GuidedRange.svelte";
  import { models } from "./models.svelte";

  let {
    slots = $bindable<ControlNetSlot[]>([]),
    available,
    disabled = false,
    prefix = "cn",
    targetWidth = null,
    targetHeight = null,
    onpickpose,
  }: {
    slots?: ControlNetSlot[];
    available?: ControlNetModel[];
    disabled?: boolean;
    prefix?: string;
    targetWidth?: number | null;
    targetHeight?: number | null;
    onpickpose?: () => void;
  } = $props();

  const allControlnets = $derived(
    (available ?? models.controlnets).filter((cn) => cn.family === "sdxl"),
  );
  const installed = $derived(allControlnets.filter((cn) => cn.available));
  const configuredCount = $derived(
    slots.filter((slot) => slot.image_id > 0).length,
  );
  const hasMissingImage = $derived(slots.some((slot) => slot.image_id <= 0));

  let nextSlotKey = 1;
  let keys = $state<number[]>(untrack(() => slots.map(() => nextSlotKey++)));
  let ownWrite = false;
  let initialized = false;

  $effect.pre(() => {
    const current = slots;
    const len = current.length;
    if (!initialized) {
      initialized = true;
      return;
    }
    if (ownWrite) {
      ownWrite = false;
      return;
    }
    keys = Array.from({ length: len }, () => nextSlotKey++);
  });

  let uploadingKeys = $state<number[]>([]);
  let uploadError = $state<string | null>(null);
  let imageSizes = $state<Record<number, { width: number; height: number }>>(
    {},
  );

  function modelOf(id: string): ControlNetModel | undefined {
    return allControlnets.find((cn) => cn.id === id);
  }

  function isUploading(key: number): boolean {
    return uploadingKeys.includes(key);
  }

  function addSlot() {
    if (
      disabled ||
      installed.length === 0 ||
      slots.length >= MAX_CONTROLNET_SLOTS
    ) {
      return;
    }
    const next = pickNextControlNet(installed, slots);
    if (next === null) {
      return;
    }
    const guide = strengthGuide(next.mode);
    const key = nextSlotKey++;
    keys = [...keys, key];
    ownWrite = true;
    slots = [
      ...slots,
      {
        controlnet: next.controlnet,
        mode: next.mode,
        image_id: 0,
        strength: guide.initial,
        start_percent: 0.0,
        end_percent: 0.8,
      },
    ];
  }

  function removeSlot(key: number) {
    const index = keys.indexOf(key);
    if (index === -1) {
      return;
    }
    keys = keys.filter((_, i) => i !== index);
    uploadingKeys = uploadingKeys.filter((k) => k !== key);
    ownWrite = true;
    slots = slots.filter((_, i) => i !== index);
  }

  function clearSlots() {
    if (disabled || slots.length === 0) {
      return;
    }
    keys = [];
    uploadingKeys = [];
    uploadError = null;
    ownWrite = true;
    slots = [];
  }

  function updateSlotByKey(key: number, patch: Partial<ControlNetSlot>) {
    const index = keys.indexOf(key);
    if (index === -1) {
      return;
    }
    ownWrite = true;
    slots = slots.map((slot, i) =>
      i === index ? { ...slot, ...patch } : slot,
    );
  }

  function changeModel(key: number, id: string) {
    const cn = modelOf(id);
    const index = keys.indexOf(key);
    if (cn === undefined || index === -1) {
      return;
    }
    const current = slots[index];
    const nextMode = cn.types.includes(current.mode)
      ? current.mode
      : cn.types[0];
    const guide = strengthGuide(nextMode);
    updateSlotByKey(key, {
      controlnet: id,
      mode: nextMode,
      ...(nextMode !== current.mode ? { strength: guide.initial } : {}),
    });
  }

  function changeMode(key: number, mode: ControlNetType) {
    const guide = strengthGuide(mode);
    updateSlotByKey(key, { mode, strength: guide.initial });
  }

  async function handleFile(key: number, file: File | undefined) {
    if (file === undefined || !keys.includes(key)) {
      return;
    }
    uploadError = null;
    if (!uploadingKeys.includes(key)) {
      uploadingKeys = [...uploadingKeys, key];
    }
    try {
      const saved = await uploadControlImage(file);
      if (saved.width > 0 && saved.height > 0) {
        imageSizes = {
          ...imageSizes,
          [saved.id]: { width: saved.width, height: saved.height },
        };
      }
      // Guard against slot deletion or external replacement while upload was in flight.
      if (keys.includes(key)) {
        updateSlotByKey(key, { image_id: saved.id });
      }
    } catch (error) {
      if (keys.includes(key)) {
        uploadError = `画像を読み込めませんでした: ${error instanceof Error ? error.message : String(error)}`;
      }
    } finally {
      uploadingKeys = uploadingKeys.filter((k) => k !== key);
    }
  }

  function onFileInput(key: number, event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    void handleFile(key, file);
  }

  function onDrop(key: number, event: DragEvent) {
    event.preventDefault();
    if (disabled) {
      return;
    }
    const file = event.dataTransfer?.files?.[0];
    void handleFile(key, file);
  }

  function onImageLoad(imageId: number, event: Event) {
    const img = event.currentTarget as HTMLImageElement;
    if (img.naturalWidth > 0 && img.naturalHeight > 0) {
      const known = imageSizes[imageId];
      if (
        known === undefined ||
        known.width !== img.naturalWidth ||
        known.height !== img.naturalHeight
      ) {
        imageSizes = {
          ...imageSizes,
          [imageId]: { width: img.naturalWidth, height: img.naturalHeight },
        };
      }
    }
  }
</script>

<details class="fold controlnet-fold" data-fold="controlnet">
  <summary>
    ControlNet（ポーズ・構図）
    {#if slots.length > 0 && hasMissingImage}
      <span class="filled warn"
        >{configuredCount}/{slots.length}件（未選択あり）</span
      >
    {:else if configuredCount > 0}
      <span class="filled">{configuredCount}件</span>
    {/if}
  </summary>

  <div class="cn-body">
    {#if installed.length === 0}
      <p class="cn-empty">
        ControlNet 未導入（SDXL 用 ControlNet モデルを導入すると利用できます）
      </p>
    {/if}

    {#if uploadError !== null}
      <p class="cn-error" role="alert">{uploadError}</p>
    {/if}

    {#each slots as slot, index (keys[index] ?? index)}
      {@const key = keys[index] ?? index}
      {@const cn = modelOf(slot.controlnet)}
      {@const guide = strengthGuide(slot.mode)}
      {@const uploading = isUploading(key)}
      {@const imgSize =
        slot.image_id > 0 ? imageSizes[slot.image_id] : undefined}
      {@const aspectWarn =
        imgSize !== undefined &&
        controlAspectMismatch(
          imgSize.width,
          imgSize.height,
          targetWidth,
          targetHeight,
        )}
      <div class="cn-slot" data-cn-slot={index}>
        <div class="cn-slot-head">
          <span class="cn-slot-title">スロット {index + 1}</span>
          <button
            type="button"
            class="btn compact danger"
            {disabled}
            onclick={() => removeSlot(key)}
          >
            削除
          </button>
        </div>

        {#if cn === undefined || !cn.available}
          <p class="cn-warn" role="status">
            このスロットの ControlNet
            モデルは未導入です（別のモデルを選ぶか削除してください）
          </p>
        {/if}

        <div
          class="cn-drop"
          role="group"
          aria-label={`スロット ${index + 1} の制御画像`}
          ondragover={(event) => event.preventDefault()}
          ondrop={(event) => onDrop(key, event)}
        >
          {#if slot.image_id > 0}
            <img
              class="cn-preview"
              src={controlImageUrl(slot.image_id)}
              alt={`制御画像 #${slot.image_id}`}
              onload={(event) => onImageLoad(slot.image_id, event)}
            />
          {:else}
            <div class="cn-placeholder">画像なし</div>
          {/if}
          {#if installed.length > 0}
            <label class="btn compact cn-file-label">
              {#if uploading}
                送信中…
              {:else if slot.image_id > 0}
                画像を変更
              {:else}
                制御画像を選択
              {/if}
              <input
                type="file"
                accept="image/png,image/jpeg,image/webp"
                class="sr-only"
                disabled={disabled || uploading}
                onchange={(event) => onFileInput(key, event)}
              />
            </label>
          {/if}
        </div>

        {#if slot.image_id <= 0}
          <p class="cn-warn" role="status" data-cn-missing-image>
            制御画像が未選択です（画像を選ぶかスロットを削除してください）
          </p>
        {:else if aspectWarn && imgSize !== undefined}
          <p class="cn-warn" role="status" data-cn-aspect-warn>
            制御画像（{imgSize.width}×{imgSize.height}）と出力サイズ（{targetWidth}×{targetHeight}）の縦横比が大きく異なります。中央トリミングで端が切れる場合があります。
          </p>
        {/if}

        <div class="cn-selects">
          <div class="cn-field">
            <label class="cn-label" for={`${prefix}-model-${index}`}
              >ControlNet モデル</label
            >
            <select
              id={`${prefix}-model-${index}`}
              disabled={disabled || installed.length === 0}
              value={slot.controlnet}
              onchange={(event) =>
                changeModel(
                  key,
                  (event.currentTarget as HTMLSelectElement).value,
                )}
            >
              {#if cn === undefined}
                <option value={slot.controlnet} disabled>
                  {slot.controlnet}（未導入）
                </option>
              {/if}
              {#each allControlnets as one (one.id)}
                <option value={one.id} disabled={!one.available}>
                  {one.name}{one.available ? "" : "（未導入）"}
                </option>
              {/each}
            </select>
          </div>

          {#if cn?.kind === "union"}
            <div class="cn-field">
              <label class="cn-label" for={`${prefix}-mode-${index}`}
                >種別</label
              >
              <select
                id={`${prefix}-mode-${index}`}
                disabled={disabled || installed.length === 0}
                value={slot.mode}
                onchange={(event) =>
                  changeMode(
                    key,
                    (event.currentTarget as HTMLSelectElement)
                      .value as ControlNetType,
                  )}
              >
                {#each cn.types as mode (mode)}
                  <option value={mode}>
                    {CONTROLNET_TYPE_LABELS[mode] ?? mode}
                  </option>
                {/each}
              </select>
            </div>
          {:else}
            <p class="cn-mode-fixed">
              種別: {CONTROLNET_TYPE_LABELS[slot.mode] ?? slot.mode}
            </p>
          {/if}
        </div>

        <GuidedRange
          id={`${prefix}-strength-${index}`}
          label="強度 (strength)"
          value={slot.strength}
          min={0}
          max={1.5}
          step={0.05}
          recMin={guide.recMin}
          recMax={guide.recMax}
          presets={guide.presets}
          disabled={disabled || installed.length === 0}
          onchange={(next) => updateSlotByKey(key, { strength: next })}
        />

        <GuidedRange
          id={`${prefix}-end-${index}`}
          label="終了位置 (end_percent)"
          value={slot.end_percent}
          min={0.1}
          max={1.0}
          step={0.05}
          recMin={END_PERCENT_REC_MIN}
          recMax={END_PERCENT_REC_MAX}
          presets={END_PERCENT_PRESETS}
          disabled={disabled || installed.length === 0}
          onchange={(next) =>
            updateSlotByKey(key, {
              end_percent: next,
              ...(slot.start_percent >= next
                ? {
                    start_percent: Math.max(
                      0,
                      Number((next - 0.05).toFixed(2)),
                    ),
                  }
                : {}),
            })}
        />

        <div class="cn-start">
          <label class="cn-label" for={`${prefix}-start-${index}`}
            >開始位置 (start_percent)</label
          >
          <input
            id={`${prefix}-start-${index}`}
            type="number"
            min="0"
            max="0.95"
            step="0.05"
            value={slot.start_percent}
            disabled={disabled || installed.length === 0}
            onchange={(event) => {
              const raw = Number(
                (event.currentTarget as HTMLInputElement).value,
              );
              if (!Number.isFinite(raw)) return;
              const clamped = Math.max(
                0,
                Math.min(
                  Number((slot.end_percent - 0.05).toFixed(2)),
                  Math.min(0.95, raw),
                ),
              );
              updateSlotByKey(key, { start_percent: clamped });
            }}
          />
        </div>
      </div>
    {/each}

    {#if installed.length > 0 || slots.length > 0 || onpickpose !== undefined}
      <div class="cn-footer">
        {#if installed.length > 0}
          <button
            type="button"
            class="btn compact cn-add"
            disabled={disabled || slots.length >= MAX_CONTROLNET_SLOTS}
            onclick={addSlot}
          >
            スロットを追加（{slots.length}/{MAX_CONTROLNET_SLOTS}）
          </button>
        {/if}
        {#if slots.length > 0}
          <button
            type="button"
            class="btn compact danger"
            {disabled}
            onclick={clearSlots}
          >
            すべて解除
          </button>
        {/if}
        {#if onpickpose !== undefined}
          <button
            type="button"
            class="btn compact"
            {disabled}
            onclick={onpickpose}
          >
            保存済みポーズから選ぶ
          </button>
        {/if}
      </div>
    {/if}
  </div>
</details>

<style lang="sass">
  .filled
    margin-left: var(--sp-1)
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    font-size: var(--fs-xs)
    font-weight: 400

    &.warn
      border-color: var(--c-warn)
      color: var(--c-warn)

  .cn-body
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    margin-top: var(--sp-2)

  .cn-empty
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .cn-error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .cn-warn
    margin: 0
    color: var(--c-warn)
    font-size: var(--fs-xs)

  .cn-slot
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding-top: var(--sp-2)
    border-top: 1px solid var(--c-border-subtle)

  .cn-slot-head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .cn-slot-title
    font-size: var(--fs-sm)
    font-weight: 600

  .cn-drop
    display: flex
    align-items: center
    gap: var(--sp-2)

  .cn-preview, .cn-placeholder
    width: 64px
    height: 64px
    flex: 0 0 64px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-wash-base)

  .cn-preview
    object-fit: cover

  .cn-placeholder
    display: flex
    align-items: center
    justify-content: center
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .cn-file-label
    position: relative
    cursor: pointer

  .sr-only
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip: rect(0, 0, 0, 0)

  .cn-selects
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .cn-field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .cn-label
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .cn-mode-fixed
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  select, input[type="number"]
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  .cn-start
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

    input[type="number"]
      width: 96px
      min-height: 36px
      padding: var(--sp-1) var(--sp-2)

  .cn-footer
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)

  .cn-add
    align-self: flex-start
</style>
