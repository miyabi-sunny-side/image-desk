<script lang="ts">
  import { candidatePicture, type Candidate } from "./api";
  import Icon from "./Icon.svelte";
  import { cellLabel } from "./words";

  let {
    candidate,
    index,
    total,
    current,
    onopen,
    onfocus,
    onfinal,
    onmenu,
  }: {
    candidate: Candidate;
    index: number;
    total: number;
    /** Whether the keys act on it: the one cell of the list in the order of Tab. */
    current: boolean;
    onopen: (id: number) => void;
    onfocus: (id: number) => void;
    /** Asks for the finished picture of the candidate. */
    onfinal?: (id: number) => void;
    /** Asks for the menu of the candidate, by the pointer or by a key. */
    onmenu?: (event: MouseEvent | KeyboardEvent, id: number) => void;
  } = $props();

  const final = $derived(candidate.final);
  /** Whether its finished picture can be asked for: drawn, and none asked for or drawn of
   * it. */
  const askable = $derived(
    candidate.state === "done" &&
      (final === null ||
        final.state === "failed" ||
        final.state === "cancelled"),
  );
  const FINAL_NAMES = {
    waiting: "待機",
    running: "本番中",
    done: "本番済",
    failed: "失敗",
  } as const;
</script>

<div class="slot">
  <button
    class="cell"
    type="button"
    data-cell
    data-id={candidate.id}
    data-state={candidate.state}
    tabindex={current ? 0 : -1}
    aria-label={cellLabel(candidate, index, total)}
    onclick={() => onopen(candidate.id)}
    onfocus={() => onfocus(candidate.id)}
    oncontextmenu={(event) => onmenu?.(event, candidate.id)}
    onkeydown={(event) => onmenu?.(event, candidate.id)}
  >
    {#if candidate.state === "done"}
      <img
        src={candidatePicture(candidate.id)}
        alt=""
        width="128"
        height="128"
        loading="lazy"
        decoding="async"
      />
    {:else if candidate.state === "running"}
      <span class="spinner" aria-hidden="true"></span>
    {:else if candidate.state === "failed"}
      <span class="failed" aria-hidden="true">
        <Icon name="triangle-alert" />
        <span class="why">{candidate.error ?? "失敗"}</span>
      </span>
    {:else if candidate.state === "cancelled"}
      <span class="note" aria-hidden="true">取り消し</span>
    {/if}
    {#if final !== null && final.state !== "cancelled"}
      <span class="badge" data-final={final.state} aria-hidden="true">
        {#if final.state === "running"}
          <span class="spinner"></span>
        {:else if final.state === "done"}
          <Icon name="check" />
        {:else if final.state === "failed"}
          <Icon name="triangle-alert" />
        {:else}
          <Icon name="clock" />
        {/if}{FINAL_NAMES[final.state]}
      </span>
    {/if}
  </button>
  <!-- what the key f does, for a pointer over the picture: out of the order of Tab -->
  {#if askable && onfinal !== undefined}
    <button
      class="btn compact over"
      type="button"
      tabindex="-1"
      data-ask-final
      aria-label="{index + 1}枚目の本番を出力"
      onclick={() => onfinal(candidate.id)}>本番を出力</button
    >
  {/if}
</div>

<style lang="sass">
  .slot
    position: relative

  // the state of its finished picture, told by an icon and a word at its corner
  .badge
    position: absolute
    top: var(--sp-1)
    right: var(--sp-1)
    display: inline-flex
    align-items: center
    gap: 2px
    height: 22px
    padding: 0 6px 0 4px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 600
    line-height: 1
    white-space: nowrap

    :global(.icon)
      width: 14px
      height: 14px

    .spinner
      width: 12px
      height: 12px
      margin: 0 2px 0 0

    &[data-final="done"]
      border-color: var(--c-accent)
      color: var(--c-accent-text)

    &[data-final="failed"]
      color: var(--c-danger)

  // shown while a pointer is over the picture, at its foot
  .slot .over
    position: absolute
    right: var(--sp-1)
    bottom: var(--sp-1)
    left: var(--sp-1)
    display: none
    justify-content: center

  .slot:hover .over
    display: inline-flex
</style>
