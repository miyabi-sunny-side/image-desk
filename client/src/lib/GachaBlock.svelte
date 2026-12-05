<script lang="ts">
  import ActionMenu from "./ActionMenu.svelte";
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
    onfinal,
    onmenu,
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
    onfinal?: (id: number) => void;
    onmenu?: (event: MouseEvent | KeyboardEvent, id: number) => void;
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
        class="btn compact"
        type="button"
        data-reuse
        title="条件を入力欄へ戻す"
        onclick={() => onreuse(gacha)}
      >
        <Icon name="undo-2" />条件を戻す
      </button>
      <!-- one place for what stops it while it is drawn, and for what is done with it after -->
      {#if counted.open > 0}
        <button
          class="btn compact danger"
          type="button"
          data-cancel
          title="残りの下書きを中止する"
          onclick={() => oncancel(gacha)}
        >
          <Icon name="ban" />中止
        </button>
      {:else}
        <ActionMenu
          label="その他の操作"
          icon="ellipsis"
          id="gacha-{gacha.id}-menu"
          choices={[
            {
              label: "削除",
              mark: "data-delete",
              danger: true,
              run: () => ondelete(gacha),
            },
          ]}
        />
      {/if}
    </div>
  </div>
  <ul
    class="cells fit"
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
          {onfinal}
          {onmenu}
        />
      </li>
    {/each}
  </ul>
</article>

<style lang="sass">
  .gacha
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

  // what is done with it goes under what it is where the two do not fit a row
  .head
    display: flex
    flex-wrap: wrap
    align-items: flex-start
    gap: var(--sp-2)
    min-width: 0

  .about
    flex: 1 1 200px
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
</style>
