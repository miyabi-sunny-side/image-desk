<script lang="ts" module>
  import type { ControlNetType } from "./api";
  import type { RangePreset } from "./GuidedRange.svelte";

  export const MAX_CONTROLNET_SLOTS = 4;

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
          { label: "弱め", value: 0.45 },
          { label: "標準", value: 0.65 },
          { label: "強め", value: 0.8 },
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
        { label: "強め", value: 0.95 },
      ],
    };
  }

  export const END_PERCENT_PRESETS: readonly RangePreset[] = [
    { label: "序盤のみ", value: 0.5 },
    { label: "標準", value: 0.8 },
    { label: "最後まで", value: 1.0 },
  ];
</script>

<script lang="ts">
  import {
    controlImageUrl,
    uploadControlImage,
    type ControlNetModel,
    type ControlNetSlot,
  } from "./api";
  import GuidedRange from "./GuidedRange.svelte";
  import { models } from "./models.svelte";

  let {
    slots = $bindable<ControlNetSlot[]>([]),
    available,
    disabled = false,
    prefix = "cn",
    onpickpose,
  }: {
    slots?: ControlNetSlot[];
    available?: ControlNetModel[];
    disabled?: boolean;
    prefix?: string;
    onpickpose?: () => void;
  } = $props();

  const allControlnets = $derived(
    (available ?? models.controlnets).filter((cn) => cn.family === "sdxl"),
  );
  const installed = $derived(allControlnets.filter((cn) => cn.available));
  const configuredCount = $derived(
    slots.filter((slot) => slot.image_id > 0).length,
  );

  let uploadingIndex = $state<number | null>(null);
  let uploadError = $state<string | null>(null);

  function modelOf(id: string): ControlNetModel | undefined {
    return allControlnets.find((cn) => cn.id === id);
  }

  function addSlot() {
    if (
      disabled ||
      installed.length === 0 ||
      slots.length >= MAX_CONTROLNET_SLOTS
    ) {
      return;
    }
    const first = installed[0];
    // If slot 1 is already OpenPose and Depth is available, default slot 2 to Depth.
    const usedModes = new Set(slots.map((s) => s.mode));
    const preferredMode =
      first.types.find((t) => !usedModes.has(t)) ?? first.types[0];
    const guide = strengthGuide(preferredMode);
    slots = [
      ...slots,
      {
        controlnet: first.id,
        mode: preferredMode,
        image_id: 0,
        strength: guide.initial,
        start_percent: 0.0,
        end_percent: 0.8,
      },
    ];
  }

  function removeSlot(index: number) {
    slots = slots.filter((_, i) => i !== index);
  }

  function updateSlot(index: number, patch: Partial<ControlNetSlot>) {
    slots = slots.map((slot, i) =>
      i === index ? { ...slot, ...patch } : slot,
    );
  }

  function changeModel(index: number, id: string) {
    const cn = modelOf(id);
    if (cn === undefined) {
      return;
    }
    const current = slots[index];
    const nextMode = cn.types.includes(current.mode)
      ? current.mode
      : cn.types[0];
    const guide = strengthGuide(nextMode);
    updateSlot(index, {
      controlnet: id,
      mode: nextMode,
      ...(nextMode !== current.mode ? { strength: guide.initial } : {}),
    });
  }

  function changeMode(index: number, mode: ControlNetType) {
    const guide = strengthGuide(mode);
    updateSlot(index, { mode, strength: guide.initial });
  }

  async function handleFile(index: number, file: File | undefined) {
    if (file === undefined) {
      return;
    }
    uploadError = null;
    uploadingIndex = index;
    try {
      const saved = await uploadControlImage(file);
      updateSlot(index, { image_id: saved.id });
    } catch (error) {
      uploadError = `画像を読み込めませんでした: ${error instanceof Error ? error.message : String(error)}`;
    } finally {
      uploadingIndex = null;
    }
  }

  function onFileInput(index: number, event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    void handleFile(index, file);
  }

  function onDrop(index: number, event: DragEvent) {
    event.preventDefault();
    if (disabled) {
      return;
    }
    const file = event.dataTransfer?.files?.[0];
    void handleFile(index, file);
  }
</script>

<details class="fold controlnet-fold" data-fold="controlnet">
  <summary>
    ControlNet（ポーズ・構図）
    {#if configuredCount > 0}
      <span class="filled">{configuredCount}件</span>
    {:else if slots.length > 0}
      <span class="filled">{slots.length}枠</span>
    {/if}
  </summary>

  <div class="cn-body">
    {#if installed.length === 0}
      <p class="cn-empty">
        ControlNet 未導入（SDXL 用 ControlNet モデルを導入すると利用できます）
      </p>
    {:else}
      {#if uploadError !== null}
        <p class="cn-error" role="alert">{uploadError}</p>
      {/if}

      {#each slots as slot, index (index)}
        {@const cn = modelOf(slot.controlnet)}
        {@const guide = strengthGuide(slot.mode)}
        <div class="cn-slot" data-cn-slot={index}>
          <div class="cn-slot-head">
            <span class="cn-slot-title">スロット {index + 1}</span>
            <button
              type="button"
              class="btn small danger"
              {disabled}
              onclick={() => removeSlot(index)}
            >
              削除
            </button>
          </div>

          <div
            class="cn-drop"
            role="group"
            aria-label={`スロット ${index + 1} の制御画像`}
            ondragover={(event) => event.preventDefault()}
            ondrop={(event) => onDrop(index, event)}
          >
            {#if slot.image_id > 0}
              <img
                class="cn-preview"
                src={controlImageUrl(slot.image_id)}
                alt={`制御画像 #${slot.image_id}`}
              />
            {:else}
              <div class="cn-placeholder">画像なし</div>
            {/if}
            <label class="btn small cn-file-label">
              {#if uploadingIndex === index}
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
                disabled={disabled || uploadingIndex === index}
                onchange={(event) => onFileInput(index, event)}
              />
            </label>
          </div>

          <div class="cn-selects">
            <div class="cn-field">
              <label class="cn-label" for={`${prefix}-model-${index}`}
                >ControlNet モデル</label
              >
              <select
                id={`${prefix}-model-${index}`}
                {disabled}
                value={slot.controlnet}
                onchange={(event) =>
                  changeModel(
                    index,
                    (event.currentTarget as HTMLSelectElement).value,
                  )}
              >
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
                  {disabled}
                  value={slot.mode}
                  onchange={(event) =>
                    changeMode(
                      index,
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
            {:else if cn !== undefined}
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
            {disabled}
            onchange={(next) => updateSlot(index, { strength: next })}
          />

          <GuidedRange
            id={`${prefix}-end-${index}`}
            label="終了位置 (end_percent)"
            value={slot.end_percent}
            min={0.1}
            max={1.0}
            step={0.05}
            recMin={0.6}
            recMax={1.0}
            presets={END_PERCENT_PRESETS}
            {disabled}
            onchange={(next) =>
              updateSlot(index, {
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
              {disabled}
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
                updateSlot(index, { start_percent: clamped });
              }}
            />
          </div>
        </div>
      {/each}

      <div class="cn-footer">
        <button
          type="button"
          class="btn small cn-add"
          disabled={disabled || slots.length >= MAX_CONTROLNET_SLOTS}
          onclick={addSlot}
        >
          スロットを追加（{slots.length}/{MAX_CONTROLNET_SLOTS}）
        </button>
        {#if onpickpose !== undefined}
          <button
            type="button"
            class="btn small"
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
