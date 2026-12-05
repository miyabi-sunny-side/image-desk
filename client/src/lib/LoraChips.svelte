<script lang="ts">
  // Applied LoRA chips shown between the positive prompt and SentPreview. Renders nothing when
  // no LoRAs are referenced in the prompt so empty forms keep their exact vertical budget.
  import { tick } from "svelte";

  import type { Lora } from "./api";
  import Icon from "./Icon.svelte";
  import { loras } from "./loras.svelte";
  import {
    loraTriggers,
    names,
    parseLoras,
    tagOf,
    type ParsedLora,
  } from "./prompting";

  let {
    prompt,
    family = null,
    onstrength,
    ontriggers,
    onremove,
    onemptyfocus,
  }: {
    prompt: string;
    family?: string | null;
    onstrength: (name: string, strength: number) => void;
    ontriggers: (words: readonly string[]) => void;
    onremove: (name: string, words: readonly string[]) => void;
    /** Focus fallback called after removing the last remaining chip. */
    onemptyfocus?: () => void;
  } = $props();

  let listEl = $state<HTMLUListElement | undefined>();

  interface Chip {
    entry: ParsedLora;
    info: Lora | undefined;
    strength: number;
    problem: string | null;
    triggers: string[];
    missingTriggers: string[];
  }

  function problemOf(
    entries: readonly ParsedLora[],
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
      entries.some((entry) => {
        const strength = entry.strength ?? info.strength;
        return strength < -5 || strength > 5;
      })
    ) {
      return "強度が−5〜5の外";
    }
    return null;
  }

  function clampStrength(value: number): number {
    const clamped = Math.min(Math.max(value, -5), 5);
    const rounded = Math.round(clamped * 10) / 10;
    return Object.is(rounded, -0) ? 0 : rounded;
  }

  const chips = $derived.by((): Chip[] => {
    const parsed = parseLoras(prompt);
    if (parsed.length === 0) {
      return [];
    }
    const present = names(prompt);
    const grouped = new Map<string, ParsedLora[]>();
    for (const entry of parsed) {
      const key = entry.name.toLowerCase();
      const list = grouped.get(key);
      if (list === undefined) {
        grouped.set(key, [entry]);
      } else {
        list.push(entry);
      }
    }
    const result: Chip[] = [];
    for (const [key, entries] of grouped) {
      const entry = entries[0];
      const info = loras.list.find((one) => one.name.toLowerCase() === key);
      const strength = entry.strength ?? info?.strength ?? 1;
      const triggers = info === undefined ? [] : loraTriggers(info);
      const missingTriggers = triggers.filter(
        (word) => word.trim() !== "" && !present.has(tagOf(word)),
      );
      result.push({
        entry,
        info,
        strength,
        problem: problemOf(entries, info, family),
        triggers,
        missingTriggers,
      });
    }
    return result;
  });

  function step(chip: Chip, delta: number) {
    onstrength(chip.entry.name, clampStrength(chip.strength + delta));
  }

  function onNumberChange(chip: Chip, event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const raw = input.value.trim();
    if (raw === "") {
      input.value = String(chip.strength);
      return;
    }
    const parsed = Number(raw);
    if (!Number.isFinite(parsed)) {
      input.value = String(chip.strength);
      return;
    }
    const next = clampStrength(parsed);
    input.value = String(next);
    onstrength(chip.entry.name, next);
  }

  async function removeChip(chip: Chip, index: number) {
    onremove(chip.entry.name, chip.triggers);
    await tick();
    const buttons = listEl?.querySelectorAll<HTMLElement>(
      "[data-lora-chip] .remove",
    );
    if (buttons !== undefined && buttons.length > 0) {
      buttons[Math.min(index, buttons.length - 1)]?.focus({
        preventScroll: true,
      });
    } else {
      onemptyfocus?.();
    }
  }
</script>

{#if chips.length > 0}
  <ul class="lora-chips" aria-label="適用中の LoRA" bind:this={listEl}>
    {#each chips as chip, index (chip.entry.name.toLowerCase())}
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
            onclick={() => void removeChip(chip, index)}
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
