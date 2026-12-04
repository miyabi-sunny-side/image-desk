<script lang="ts">
  // The pictures of the shelf to take some of, for an edit or a character: each drawn one
  // chosen goes after those `chosen`, its number shown.
  import { finalSmall } from "./api";
  import { feed } from "./feed.svelte";
  import Modal from "./Modal.svelte";
  import { kindOf, KIND_NAMES } from "./shelf";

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
      <ul class="grid">
        {#each drawn as final (final.id)}
          {@const at = chosen.indexOf(final.id)}
          <li>
            <button
              type="button"
              aria-pressed={at >= 0}
              aria-label="{KIND_NAMES[kindOf(final)]} {final.id}{at >= 0
                ? `（${at + 1}枚目）`
                : ''}"
              data-autofocus={final === drawn[0] ? true : undefined}
              onclick={() => {
                if (at < 0) {
                  onpick(final.id);
                }
              }}
            >
              <img src={finalSmall(final.id)} alt="" loading="lazy" />
              {#if at >= 0}<span class="number">{at + 1}</span>{/if}
              {#if kindOf(final) !== "gacha"}<span class="kind"
                  >{KIND_NAMES[kindOf(final)]}</span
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
