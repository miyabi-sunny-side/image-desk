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
  }: {
    candidate: Candidate;
    index: number;
    total: number;
    /** Whether the keys act on it: the one cell of the list in the order of Tab. */
    current: boolean;
    onopen: (id: number) => void;
    onfocus: (id: number) => void;
  } = $props();

  const final = $derived(candidate.final);
</script>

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
      {/if}
    </span>
  {/if}
</button>
