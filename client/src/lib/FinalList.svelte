<script lang="ts">
  import { finalSmall, type Final } from "./api";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import { stateName } from "./words";

  let { onopen }: { onopen: (id: number) => void } = $props();

  /** How high the strip is: the pictures in it are as wide as their shape makes them. */
  const HIGH = 128;

  // the cell the keys act on: the one last in focus while it is shown, else the first
  const current = $derived(
    feed.finals.some((final) => final.id === feed.currentFinal)
      ? feed.currentFinal
      : (feed.finals[0]?.id ?? null),
  );

  /** The keys are on finished picture `id`: it is brought whole into the strip, with its ring
   * (a cell partly shown is not brought in by the focus itself). */
  function focused(id: number, cell: HTMLElement) {
    feed.currentFinal = id;
    cell.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }

  function wide(final: Final): number {
    const { width, height } = final.recipe.settings;
    return Math.round((HIGH * width) / height);
  }

  let failed = $state<string | null>(null);

  async function more() {
    failed = null;
    try {
      await feed.moreOfFinals();
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
  }
</script>

<section
  class="finals"
  data-region="finals"
  aria-labelledby="finals-title"
  data-state={feed.state}
>
  <h2 id="finals-title">本番</h2>
  {#if feed.state === "ready" && feed.finals.length === 0}
    <p class="empty">本番はまだありません</p>
  {:else if feed.finals.length > 0}
    <!-- the cells scroll it as the keys move among them: it is no stop of Tab itself -->
    <ul class="cells strip" tabindex="-1">
      {#each feed.finals as final (final.id)}
        <li>
          <button
            class="cell"
            type="button"
            data-cell
            data-id={final.id}
            data-state={final.state}
            style:width="{wide(final)}px"
            tabindex={final.id === current ? 0 : -1}
            aria-label="本番 seed {final.seed} {stateName(final.state)}"
            onclick={() => onopen(final.id)}
            onfocus={(event) => focused(final.id, event.currentTarget)}
          >
            {#if final.state === "done"}
              <img
                src={finalSmall(final.id)}
                alt=""
                width={wide(final)}
                height={HIGH}
                loading="lazy"
                decoding="async"
              />
            {:else if final.state === "running"}
              <span class="spinner" aria-hidden="true"></span>
            {:else if final.state === "waiting"}
              <span class="note" aria-hidden="true"><Icon name="clock" /></span>
            {:else if final.state === "failed"}
              <span class="failed" aria-hidden="true">
                <Icon name="triangle-alert" />
                <span class="why">{final.error ?? "失敗"}</span>
              </span>
            {:else}
              <span class="note" aria-hidden="true">取り消し</span>
            {/if}
          </button>
        </li>
      {/each}
      {#if feed.moreFinals}
        <li class="more">
          <button class="btn" type="button" onclick={() => void more()}>
            もっと見る
          </button>
        </li>
      {/if}
    </ul>
    {#if failed !== null}
      <p class="error" role="alert">読み込めませんでした: {failed}</p>
    {/if}
  {/if}
</section>

<style lang="sass">
  .finals
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

  h2
    margin: 0
    font-size: var(--fs-md)
    font-weight: 600
    line-height: 1.3

  .empty
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .more
    display: flex
    align-items: center

    .btn
      white-space: nowrap

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
