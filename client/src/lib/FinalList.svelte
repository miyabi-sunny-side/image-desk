<script lang="ts">
  import { finalSmall, type Final, type FinalKind } from "./api";
  import { album } from "./album.svelte";
  import { feed } from "./feed.svelte";
  import { imports } from "./imports.svelte";
  import { go } from "./router.svelte";
  import { models } from "./models.svelte";
  import { kindOf, KIND_NAMES, markOf } from "./shelf";
  import Icon from "./Icon.svelte";
  import ImportButton from "./ImportButton.svelte";
  import { sizeOf } from "./shelf";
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
    const { width, height } = sizeOf(final);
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
  <div class="head">
    <h2 id="finals-title">棚</h2>
    <select
      class="kind"
      aria-label="棚の絵の種類"
      value={feed.finalKind ?? ""}
      onchange={(event) =>
        void feed.showKind(
          event.currentTarget.value === ""
            ? null
            : (event.currentTarget.value as FinalKind),
        )}
    >
      <option value="">すべて</option>
      {#each Object.entries(KIND_NAMES) as [kind, label] (kind)}
        <option value={kind}>{label}</option>
      {/each}
    </select>
    <ImportButton />
    <a
      class="all"
      href="/shelf"
      onclick={(event) => {
        event.preventDefault();
        go("shelf");
      }}>一覧</a
    >
  </div>
  {#each imports.failures as why (why)}
    <p class="error" role="alert">取り込めませんでした: {why}</p>
  {/each}
  {#if feed.state === "ready" && feed.finals.length === 0}
    <p class="empty">
      {feed.finalKind === null
        ? "棚はまだ空です。本番を描くか、絵を取り込むとここに並びます"
        : `${KIND_NAMES[feed.finalKind]}の絵はまだありません`}
    </p>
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
            data-kind={kindOf(final)}
            aria-label="{markOf(final, models.list)} {kindOf(final) === 'import'
              ? (final.name ?? '')
              : `seed ${final.seed}`} {stateName(final.state)}{final.album ===
            true
              ? '（アルバム）'
              : ''}"
            data-album={final.album === true ? "" : undefined}
            onclick={() => onopen(final.id)}
            onfocus={(event) => focused(final.id, event.currentTarget)}
          >
            {#if final.state === "done"}
              <img
                class="checker"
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
            {#if kindOf(final) !== "gacha"}
              <span class="mark" aria-hidden="true"
                >{markOf(final, models.list)}</span
              >
            {/if}
            {#if final.album === true}
              <span class="kept" aria-hidden="true"
                ><Icon name="star-filled" /></span
              >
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

  .head
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  h2
    margin: 0
    font-size: var(--fs-md)
    font-weight: 600
    line-height: 1.3

  .kind
    min-height: 32px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)

  .all
    font-size: var(--fs-sm)

  // the kind of a picture that is no gacha's, told in a word over its corner
  .mark
    position: absolute
    left: 4px
    bottom: 4px
    max-width: calc(100% - 8px)
    overflow: hidden
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600
    text-overflow: ellipsis
    white-space: nowrap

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
