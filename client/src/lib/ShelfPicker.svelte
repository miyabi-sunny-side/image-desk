<script lang="ts">
  // The pictures of the shelf to take some of, for an edit or a character: each drawn one
  // chosen goes after those `chosen`, its number shown.
  import { tick } from "svelte";

  import { finalSmall } from "./api";
  import { feed } from "./feed.svelte";
  import { moved } from "./grid";
  import { action } from "./keys";
  import Modal from "./Modal.svelte";
  import { kindOf, nameOf } from "./shelf";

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

  const drawn = $derived(feed.finals.filter((final) => final.state === "done"));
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
    {#if drawn.length === 0}
      <p class="muted">棚に描き終えた絵がありません</p>
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul class="grid" bind:this={grid} {onkeydown}>
        {#each drawn as final, index (final.id)}
          {@const place = chosen.indexOf(final.id)}
          <li>
            <button
              type="button"
              aria-pressed={place >= 0}
              aria-label="{nameOf(final)} {final.id}{place >= 0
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
                  >{nameOf(final)}</span
                >{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="actions">
      {#if feed.moreFinals}
        <button
          class="btn"
          type="button"
          aria-busy={reading}
          disabled={reading}
          onclick={() => void more()}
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

  button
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

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
