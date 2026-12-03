<script lang="ts">
  import type { Gacha } from "./api";
  import CandidateCell from "./CandidateCell.svelte";
  import Icon from "./Icon.svelte";
  import { models } from "./models.svelte";
  import { counts, when } from "./words";

  let {
    gacha,
    current,
    now,
    onopen,
    onfocus,
    onreuse,
    oncancel,
    ondelete,
  }: {
    gacha: Gacha;
    /** The candidate the keys act on, if it is of this gacha. */
    current: number | null;
    /** The time the times are told against. */
    now: number;
    onopen: (id: number) => void;
    onfocus: (id: number) => void;
    onreuse: (gacha: Gacha) => void;
    oncancel: (gacha: Gacha) => void;
    ondelete: (gacha: Gacha) => void;
  } = $props();

  const counted = $derived(counts(gacha.candidates));
  const model = $derived(
    models.list.find((one) => one.id === gacha.recipe.model)?.name ??
      gacha.recipe.model,
  );
</script>

<article
  class="gacha"
  data-gacha={gacha.id}
  aria-labelledby="gacha-{gacha.id}-prompt"
>
  <div class="head">
    <div class="about">
      <h3 id="gacha-{gacha.id}-prompt" title={gacha.recipe.positive}>
        {gacha.recipe.positive}
      </h3>
      <p class="meta">
        <span>{model}</span>
        <span>{gacha.recipe.settings.width}×{gacha.recipe.settings.height}</span
        >
        <span>{when(gacha.created, now)}</span>
        {#if counted.open > 0}
          <span class="progress">
            <span class="spinner" aria-hidden="true"
            ></span>{counted.done}/{counted.total}
          </span>
        {:else}
          <span>{counted.done}/{counted.total}</span>
        {/if}
        {#if counted.failed > 0}
          <span class="failed">失敗 {counted.failed}</span>
        {/if}
        {#if counted.cancelled > 0}
          <span>取り消し {counted.cancelled}</span>
        {/if}
      </p>
    </div>
    <div class="actions">
      <button
        class="icon-btn"
        type="button"
        aria-label="条件を入力欄へ戻す"
        title="条件を入力欄へ戻す"
        onclick={() => onreuse(gacha)}
      >
        <Icon name="undo-2" />
      </button>
      <button
        class="icon-btn"
        type="button"
        aria-label="取り消し"
        title="取り消し"
        disabled={counted.open === 0}
        onclick={() => oncancel(gacha)}
      >
        <Icon name="ban" />
      </button>
      <button
        class="icon-btn"
        type="button"
        aria-label="削除"
        title="削除"
        onclick={() => ondelete(gacha)}
      >
        <Icon name="trash" />
      </button>
    </div>
  </div>
  <ul
    class="cells"
    style:--ratio="{gacha.recipe.settings.width} / {gacha.recipe.settings
      .height}"
  >
    {#each gacha.candidates as candidate, index (candidate.id)}
      <li>
        <CandidateCell
          {candidate}
          {index}
          total={gacha.candidates.length}
          current={candidate.id === current}
          {onopen}
          {onfocus}
        />
      </li>
    {/each}
  </ul>
</article>

<style lang="sass">
  // the columns of the cells are the gacha's, so that its head ends where they do
  // (DESIGN.md, 絵の並び)
  .gacha
    display: grid
    grid-template-columns: repeat(auto-fill, 128px)
    gap: var(--sp-2)

  @media (max-width: 423px)
    .gacha
      grid-template-columns: repeat(3, minmax(0, 1fr))

  .head
    grid-column: 1 / -1
    display: flex
    align-items: flex-start
    gap: var(--sp-2)
    min-width: 0

  .cells
    grid-column: 1 / -1
    display: grid
    grid-template-columns: subgrid
    row-gap: var(--sp-2)

  .about
    flex: 1
    min-width: 0

  h3
    margin: 0
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.4

  .meta
    display: flex
    flex-wrap: wrap
    gap: 0 var(--sp-3)
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
    line-height: 1.5

  .progress .spinner
    width: 0.9rem
    height: 0.9rem
    margin-right: var(--sp-1)

  .failed
    color: var(--c-danger)

  .actions
    display: flex
    flex-shrink: 0
    gap: var(--sp-1)

  .icon-btn:disabled
    opacity: 0.5
    cursor: default

    &:hover
      background: transparent
</style>
