<script lang="ts">
  // Applied LoRA chips shown between the positive prompt and SentPreview. Renders nothing when
  // no LoRAs are referenced in the prompt so empty forms keep their exact vertical budget.
  import type { Lora } from "./api";
  import Icon from "./Icon.svelte";
  import { loras } from "./loras.svelte";
  import { names, parseLoras, tagOf, type ParsedLora } from "./prompting";

  let {
    prompt,
    family = null,
    onstrength,
    ontriggers,
    onremove,
  }: {
    prompt: string;
    family?: string | null;
    onstrength: (name: string, strength: number) => void;
    ontriggers: (words: readonly string[]) => void;
    onremove: (name: string, words: readonly string[]) => void;
  } = $props();

  interface Chip {
    entry: ParsedLora;
    info: Lora | undefined;
    strength: number;
    problem: string | null;
    missingTriggers: string[];
  }

  function problemOf(
    entry: ParsedLora,
    info: Lora | undefined,
    currentFamily: string | null,
  ): string | null {
    if (info === undefined) {
      return "未導入";
    }
    if (info.state !== "ready") {
      return "未取得";
    }
    if (info.family === null) {
      return "系統が未定";
    }
    if (currentFamily !== null && info.family !== currentFamily) {
      return "別の系統";
    }
    if (
      entry.strength !== null &&
      (entry.strength < -5 || entry.strength > 5)
    ) {
      return "強度が−5〜5の外";
    }
    return null;
  }

  const chips = $derived.by((): Chip[] => {
    const parsed = parseLoras(prompt);
    if (parsed.length === 0) {
      return [];
    }
    const present = names(prompt);
    const seen = new Set<string>();
    const result: Chip[] = [];
    for (const entry of parsed) {
      const key = entry.name.toLowerCase();
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      const info = loras.list.find((one) => one.name.toLowerCase() === key);
      const strength = entry.strength ?? info?.strength ?? 1;
      const missingTriggers = (info?.trained_words ?? []).filter(
        (word) => word.trim() !== "" && !present.has(tagOf(word)),
      );
      result.push({
        entry,
        info,
        strength,
        problem: problemOf(entry, info, family),
        missingTriggers,
      });
    }
    return result;
  });

  function step(chip: Chip, delta: number) {
    const next = Math.round((chip.strength + delta) * 10) / 10;
    onstrength(chip.entry.name, next);
  }

  function onNumberChange(chip: Chip, event: Event) {
    const raw = (event.currentTarget as HTMLInputElement).value.trim();
    const parsed = Number(raw);
    if (!Number.isFinite(parsed)) {
      return;
    }
    onstrength(chip.entry.name, parsed);
  }
</script>

{#if chips.length > 0}
  <ul class="lora-chips" aria-label="適用中の LoRA">
    {#each chips as chip (chip.entry.name.toLowerCase())}
      <li
        class="chip"
        class:warn={chip.problem !== null}
        data-lora-chip={chip.entry.name}
      >
        <div class="top">
          <span class="name">{chip.entry.name}</span>
          {#if chip.problem !== null}
            <span class="problem" role="status">
              <Icon name="triangle-alert" />{chip.problem}
            </span>
          {/if}
          <button
            class="icon-btn danger remove"
            type="button"
            aria-label="{chip.entry.name} を外す"
            title="外す"
            onclick={() =>
              onremove(chip.entry.name, chip.info?.trained_words ?? [])}
          >
            <Icon name="x" />
          </button>
        </div>
        <div class="controls">
          <div class="strength">
            <button
              class="step"
              type="button"
              aria-label="{chip.entry.name} の強度を下げる"
              onclick={() => step(chip, -0.1)}>−</button
            >
            <input
              type="number"
              min="-5"
              max="5"
              step="0.1"
              aria-label="{chip.entry.name} の強度"
              value={chip.strength}
              onchange={(event) => onNumberChange(chip, event)}
            />
            <button
              class="step"
              type="button"
              aria-label="{chip.entry.name} の強度を上げる"
              onclick={() => step(chip, 0.1)}>＋</button
            >
          </div>
          {#if chip.missingTriggers.length > 0}
            <button
              class="trigger-btn"
              type="button"
              onclick={() => ontriggers(chip.missingTriggers)}
            >
              トリガー追加
            </button>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style lang="sass">
  .lora-chips
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    margin: 0
    padding: 0
    list-style: none

  .chip
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    padding: var(--sp-1) var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-wash-base)

    &.warn
      border-color: var(--c-danger)

  .top
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-width: 0

  .name
    font-size: var(--fs-sm)
    font-weight: 500
    overflow-wrap: anywhere

  .problem
    display: inline-flex
    align-items: center
    gap: 2px
    color: var(--c-danger)
    font-size: var(--fs-xs)
    white-space: nowrap

    :global(.icon)
      width: 14px
      height: 14px

  .remove
    margin-left: auto
    width: 26px
    height: 26px

    :global(.icon)
      width: 16px
      height: 16px

  .controls
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .strength
    display: inline-flex
    align-items: center
    gap: 2px

    input
      width: 64px
      height: 28px
      padding: 0 var(--sp-1)
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-sm)
      background: var(--c-input)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-xs)
      font-variant-numeric: tabular-nums
      text-align: center

      &:focus-visible
        border-color: var(--c-accent)

  .step
    display: inline-flex
    align-items: center
    justify-content: center
    width: 28px
    height: 28px
    padding: 0
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

  .trigger-btn
    height: 28px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-accent-text)
    font: inherit
    font-size: var(--fs-xs)
    white-space: nowrap
    cursor: pointer

    &:hover
      background: var(--c-hover-1)
</style>
