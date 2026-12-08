<script lang="ts">
  // Reusable guided range slider with recommended zone highlight, out-of-range warning, and
  // preset buttons (shared with img2img and ControlNet controls).
  export interface RangePreset {
    label: string;
    value: number;
  }

  let {
    id,
    label,
    value,
    min,
    max,
    step = 0.05,
    recMin,
    recMax,
    presets = [],
    disabled = false,
    onchange,
  }: {
    id: string;
    label: string;
    value: number;
    min: number;
    max: number;
    step?: number;
    recMin: number;
    recMax: number;
    presets?: readonly RangePreset[];
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  const outOfRange = $derived(value < recMin - 1e-9 || value > recMax + 1e-9);
  const fmt = (n: number): string =>
    Number.isInteger(step) ? String(Math.round(n)) : n.toFixed(2);

  const trackBackground = $derived.by(() => {
    const span = Math.max(max - min, 1e-9);
    const start = Math.max(0, Math.min(100, ((recMin - min) / span) * 100));
    const end = Math.max(start, Math.min(100, ((recMax - min) / span) * 100));
    if (outOfRange) {
      return `linear-gradient(to right, var(--c-warn) 0% ${start}%, var(--c-accent-subtle) ${start}% ${end}%, var(--c-warn) ${end}% 100%)`;
    }
    return `linear-gradient(to right, var(--c-border) 0% ${start}%, var(--c-accent-subtle) ${start}% ${end}%, var(--c-border) ${end}% 100%)`;
  });

  function oninput(event: Event) {
    onchange(Number((event.currentTarget as HTMLInputElement).value));
  }
</script>

<div class="guided-range" data-warn={outOfRange ? "true" : undefined}>
  <div class="head">
    <label class="label" for={id}>{label}</label>
    <span class="readout" class:warn={outOfRange}>
      <span class="num">{fmt(value)}</span>
      {#if outOfRange}
        <span class="warn-text">推奨外</span>
      {/if}
    </span>
  </div>
  <input
    {id}
    type="range"
    {min}
    {max}
    {step}
    {value}
    {disabled}
    class:warn={outOfRange}
    style:--track-bg={trackBackground}
    {oninput}
  />
  <div class="sub">
    <span class="rec">推奨: {fmt(recMin)}〜{fmt(recMax)}</span>
    {#if presets.length > 0}
      <div class="presets" role="group" aria-label={`${label}のプリセット`}>
        {#each presets as preset (preset.label)}
          <button
            type="button"
            class="pill"
            aria-pressed={Math.abs(value - preset.value) < 1e-6}
            {disabled}
            onclick={() => onchange(preset.value)}
          >
            {preset.label}
          </button>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style lang="sass">
  .guided-range
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .head
    display: flex
    align-items: baseline
    justify-content: space-between
    gap: var(--sp-2)

  .readout
    display: inline-flex
    align-items: baseline
    gap: var(--sp-1)
    font-size: var(--fs-sm)
    font-weight: 600
    font-variant-numeric: tabular-nums

    &.warn
      color: var(--c-warn)

  .warn-text
    font-size: var(--fs-xs)
    font-weight: 600

  input[type="range"]
    width: 100%
    height: 28px
    margin: 0
    padding: 0
    border: none
    background: transparent
    appearance: none
    -webkit-appearance: none
    cursor: pointer

    &::-webkit-slider-runnable-track
      height: 8px
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-full)
      background: var(--track-bg)

    &::-moz-range-track
      height: 8px
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-full)
      background: var(--track-bg)

    &::-webkit-slider-thumb
      -webkit-appearance: none
      appearance: none
      width: 20px
      height: 20px
      margin-top: -7px
      border: 2px solid var(--c-surface-raised)
      border-radius: 50%
      background: var(--c-accent)
      box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25)

    &::-moz-range-thumb
      width: 20px
      height: 20px
      border: 2px solid var(--c-surface-raised)
      border-radius: 50%
      background: var(--c-accent)
      box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25)

    &.warn
      &::-webkit-slider-runnable-track
        border-color: var(--c-warn)

      &::-moz-range-track
        border-color: var(--c-warn)

      &::-webkit-slider-thumb
        background: var(--c-warn)

      &::-moz-range-thumb
        background: var(--c-warn)

    &:focus-visible
      outline: none

      &::-webkit-slider-thumb
        outline: 2px solid var(--c-accent)
        outline-offset: 2px

      &::-moz-range-thumb
        outline: 2px solid var(--c-accent)
        outline-offset: 2px

    &.warn:focus-visible
      &::-webkit-slider-thumb
        outline-color: var(--c-warn)

      &::-moz-range-thumb
        outline-color: var(--c-warn)

    &:disabled
      opacity: 0.5
      cursor: default

  .sub
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .rec
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums

  .presets
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .pill
    min-height: 28px
    padding: 2px var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 500
    cursor: pointer

    &:hover:not(:disabled)
      background: var(--c-hover-1)

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-text)

    &:disabled
      opacity: 0.5
      cursor: default
</style>
