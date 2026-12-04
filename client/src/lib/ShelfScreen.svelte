<script lang="ts">
  // The shelf at a path of its own: every finished picture, the newest first, of one kind when
  // asked, read on as far as wanted; the keys move among them as among the cells of the gachas.
  import { tick } from "svelte";

  import { finalSmall, type FinalKind } from "./api";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import ImportButton from "./ImportButton.svelte";
  import { imports } from "./imports.svelte";
  import { loadModels } from "./models.svelte";
  import { kindOf, KIND_NAMES } from "./shelf";
  import { stateName } from "./words";

  let { onopen }: { onopen: (id: number) => void } = $props();

  let title = $state<HTMLElement | undefined>();
  let reading = $state(false);
  let failed = $state<string | null>(null);

  $effect(() => {
    title?.focus({ preventScroll: true });
  });

  // the names of the models the viewer tells, also when the page opens here
  $effect(() => {
    void loadModels();
  });

  const current = $derived(
    feed.finals.some((final) => final.id === feed.currentFinal)
      ? feed.currentFinal
      : (feed.finals[0]?.id ?? null),
  );

  async function more() {
    reading = true;
    failed = null;
    const from = feed.finals.length;
    try {
      await feed.moreOfFinals();
      await tick();
      document
        .querySelector<HTMLElement>(
          `.shelf-screen [data-cell][data-id="${feed.finals[from]?.id}"]`,
        )
        ?.focus();
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    } finally {
      reading = false;
    }
  }
</script>

<div class="shelf-screen" data-screen="shelf">
  <div class="head">
    <h1 tabindex="-1" bind:this={title}>棚</h1>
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
  </div>
  {#each imports.failures as why (why)}
    <p class="error" role="alert">取り込めませんでした: {why}</p>
  {/each}
  {#if feed.state === "ready" && feed.finals.length === 0}
    <p class="muted">
      {feed.finalKind === null
        ? "棚はまだ空です"
        : `${KIND_NAMES[feed.finalKind]}の絵はまだありません`}
    </p>
  {:else}
    <ul class="cells grid" data-region="finals">
      {#each feed.finals as final (final.id)}
        <li>
          <button
            class="cell"
            type="button"
            data-cell
            data-id={final.id}
            data-state={final.state}
            data-kind={kindOf(final)}
            tabindex={final.id === current ? 0 : -1}
            aria-label="{KIND_NAMES[kindOf(final)]} {final.id} {stateName(
              final.state,
            )}"
            onclick={() => onopen(final.id)}
            onfocus={() => (feed.currentFinal = final.id)}
          >
            {#if final.state === "done"}
              <img src={finalSmall(final.id)} alt="" loading="lazy" />
            {:else if final.state === "running"}
              <span class="spinner" aria-hidden="true"></span>
            {:else if final.state === "waiting"}
              <span class="note" aria-hidden="true"><Icon name="clock" /></span>
            {:else if final.state === "failed"}
              <span class="note" aria-hidden="true"
                ><Icon name="triangle-alert" /></span
              >
            {/if}
            {#if kindOf(final) !== "gacha"}
              <span class="mark" aria-hidden="true"
                >{KIND_NAMES[kindOf(final)]}</span
              >
            {/if}
          </button>
        </li>
      {/each}
    </ul>
    {#if reading}
      <p class="muted" role="status">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if feed.moreFinals}
      <button class="btn more" type="button" onclick={() => void more()}
        >続きを読み込む</button
      >
    {:else if feed.finals.length > 0}
      <p class="muted">ここまで（{feed.finals.length}枚）</p>
    {/if}
    {#if failed !== null}
      <p class="error" role="alert">読み込めませんでした: {failed}</p>
    {/if}
  {/if}
</div>

<style lang="sass">
  .shelf-screen
    display: flex
    flex-direction: column
    gap: var(--sp-4)
    width: 100%
    max-width: 1600px
    margin: 0 auto

  .head
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  h1
    margin: 0 var(--sp-2) 0 0
    font-size: var(--fs-xl)
    font-weight: 600

    &:focus
      outline: none

  .kind
    min-height: 32px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)

  p
    margin: 0

  .muted
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  // squares of 128px, each picture whole in its square, as many to a row as fit
  .grid
    display: grid
    grid-template-columns: repeat(auto-fill, 128px)
    gap: var(--sp-2)

  .cell
    width: 128px
    height: 128px

    img
      width: 100%
      height: 100%
      object-fit: contain

  .mark
    position: absolute
    left: 4px
    bottom: 4px
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600

  .more
    align-self: flex-start
</style>
