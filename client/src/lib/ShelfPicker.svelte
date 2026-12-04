<script lang="ts">
  // The pictures of the shelf to take some of, for an edit or a character: each drawn one
  // chosen goes after those `chosen`, its number shown. Those of the album may be shown
  // instead, narrowed by their labels.
  import { tick } from "svelte";

  import { fetchAlbum, finalSmall, type AlbumEntry, type Final } from "./api";
  import { album } from "./album.svelte";
  import { feed } from "./feed.svelte";
  import { moved } from "./grid";
  import { action } from "./keys";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import { kindOf, markOf } from "./shelf";

  let {
    lead,
    chosen,
    note = null,
    onpick,
    onclose,
  }: {
    /** Where what is chosen goes, and how many it holds. */
    lead: string;
    /** The pictures taken already, in their order. */
    chosen: readonly number[];
    /** What was told of the last one chosen, such as that no more are taken. */
    note?: string | null;
    onpick: (id: number) => void;
    onclose: () => void;
  } = $props();

  /** Where the pictures are taken from: all the shelf, or the album. */
  let from = $state<"shelf" | "album">("shelf");
  let labels = $state<number[]>([]);
  let kept = $state<AlbumEntry[]>([]);
  let keptTotal = $state(0);
  const PAGE = 60;

  async function readAlbum(offset = 0) {
    reading = true;
    try {
      const page = await fetchAlbum(labels, offset, PAGE);
      kept = offset === 0 ? page.pictures : [...kept, ...page.pictures];
      keptTotal = page.total;
    } catch {
      // the shelf stays to choose from
    } finally {
      reading = false;
    }
  }

  $effect(() => {
    void labels;
    if (from === "album") {
      at = 0;
      void readAlbum();
    }
  });

  function toggleLabel(id: number) {
    labels = labels.includes(id)
      ? labels.filter((one) => one !== id)
      : [...labels, id];
  }

  const drawn = $derived<Final[]>(
    from === "album"
      ? kept
      : feed.finals.filter((final) => final.state === "done"),
  );
  let reading = $state(false);
  /** The picture the keys are on: the one stop of the keys in the grid. */
  let at = $state(0);
  let grid = $state<HTMLElement | undefined>();

  /** How many pictures a row holds, as they are laid out. */
  function columns(): number {
    const cells = [...(grid?.querySelectorAll("button") ?? [])];
    const top = cells[0]?.getBoundingClientRect().top ?? 0;
    return cells.filter(
      (cell) => Math.abs(cell.getBoundingClientRect().top - top) < 1,
    ).length;
  }

  /** The arrows and h j k l move among the pictures, a row as they are laid out. */
  async function onkeydown(event: KeyboardEvent) {
    const way = action(event, "list");
    if (way !== "left" && way !== "right" && way !== "up" && way !== "down") {
      return;
    }
    event.preventDefault();
    at = moved([drawn.length], [columns()], { gacha: 0, index: at }, way).index;
    await tick();
    grid?.querySelectorAll<HTMLElement>("button")[at]?.focus();
  }

  async function more() {
    reading = true;
    try {
      await feed.moreOfFinals();
    } finally {
      reading = false;
    }
  }
</script>

<Modal title="棚から選ぶ" size="wide" {onclose}>
  <div class="picker">
    <p class="muted">{lead}</p>
    {#if note !== null}
      <p class="note" role="status">{note}</p>
    {/if}
    <div class="from" role="group" aria-label="選ぶ所">
      <button
        class="chip"
        type="button"
        aria-pressed={from === "shelf"}
        onclick={() => (from = "shelf")}>棚</button
      >
      <button
        class="chip"
        type="button"
        aria-pressed={from === "album"}
        onclick={() => (from = "album")}
        >アルバム{album.count > 0 ? ` ${album.count}` : ""}</button
      >
    </div>
    {#if from === "album" && album.labels.length > 0}
      <div class="from" role="group" aria-label="ラベルで絞る">
        {#each album.labels as label (label.id)}
          <button
            class="chip"
            type="button"
            aria-pressed={labels.includes(label.id)}
            onclick={() => toggleLabel(label.id)}
            >{label.name}<span class="count">{label.count}</span></button
          >
        {/each}
      </div>
    {/if}
    {#if drawn.length === 0}
      <p class="muted">
        {from === "album"
          ? labels.length > 0
            ? "当てはまる絵はアルバムにありません"
            : "アルバムはまだ空です"
          : "棚に描き終えた絵がありません"}
      </p>
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul class="grid" bind:this={grid} {onkeydown}>
        {#each drawn as final, index (final.id)}
          {@const place = chosen.indexOf(final.id)}
          <li>
            <button
              type="button"
              aria-pressed={place >= 0}
              aria-label="{markOf(final, models.list)} {final.id}{place >= 0
                ? `（${place + 1}枚目）`
                : ''}"
              tabindex={index === Math.min(at, drawn.length - 1) ? 0 : -1}
              data-autofocus={index === Math.min(at, drawn.length - 1)
                ? true
                : undefined}
              onfocus={() => (at = index)}
              onclick={() => {
                if (place < 0) {
                  onpick(final.id);
                }
              }}
            >
              <img
                class="checker"
                src={finalSmall(final.id)}
                alt=""
                loading="lazy"
              />
              {#if place >= 0}<span class="number">{place + 1}</span>{/if}
              {#if kindOf(final) !== "gacha"}<span class="kind"
                  >{markOf(final, models.list)}</span
                >{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="actions">
      {#if from === "shelf" ? feed.moreFinals : kept.length < keptTotal}
        <button
          class="btn"
          type="button"
          aria-busy={reading}
          disabled={reading}
          onclick={() =>
            void (from === "shelf" ? more() : readAlbum(kept.length))}
        >
          {#if reading}<span class="spinner" aria-hidden="true"
            ></span>{/if}もっと見る
        </button>
      {/if}
      <button class="btn" type="button" onclick={onclose}>閉じる</button>
    </div>
  </div>
</Modal>

<style lang="sass">
  .picker
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  p
    margin: 0

  .muted
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .note
    font-size: var(--fs-sm)

  .grid
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(112px, 1fr))
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

  .grid button
    position: relative
    display: block
    width: 100%
    padding: 0
    border: 2px solid transparent
    border-radius: var(--radius-sm)
    background: var(--c-wash-base)
    cursor: pointer

    &[aria-pressed="true"]
      border-color: var(--c-accent)

    img
      display: block
      width: 100%
      aspect-ratio: 1
      object-fit: cover
      border-radius: var(--radius-sm)

  .number, .kind
    position: absolute
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600

  .number
    top: 4px
    left: 4px

  .kind
    right: 4px
    bottom: 4px
    max-width: calc(100% - 8px)
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

  // where the pictures are taken from, and the labels the album's are narrowed by
  .from
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .chip
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    width: auto
    min-height: 32px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)
    cursor: pointer

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

  .count
    color: var(--c-muted)
    font-variant-numeric: tabular-nums

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
