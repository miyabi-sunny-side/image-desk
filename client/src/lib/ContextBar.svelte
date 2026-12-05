<script lang="ts">
  // The bar over a desk: what shows the form or puts it away, which pictures are shown beside
  // it, and how large; at its end, in a wide window, what the page tells of the desk. On the
  // other screens of a wide window it is there only while something is told.
  import type { Snippet } from "svelte";

  import Icon from "./Icon.svelte";
  import { panels, type Desk, type View } from "./panels.svelte";
  import Segments from "./Segments.svelte";
  import ThumbSizes from "./ThumbSizes.svelte";

  let {
    desk,
    wide,
    status,
  }: {
    /** The desk shown, if the screen is one. */
    desk: Desk | null;
    wide: boolean;
    /** What a wide window tells at the end of the bar. */
    status?: Snippet;
  } = $props();

  const VIEWS: { value: View; label: string }[] = [
    { value: "feed", label: "候補フィード" },
    { value: "shelf", label: "最近の棚" },
  ];

  /** The words by their categories take the place of the pictures in a wide window: what
   * chooses among the pictures waits until they close. */
  const covered = $derived(wide && panels.tags);
</script>

<!-- the band at the top of a wide window; a narrow one has its own, and this in its page -->
<svelte:element
  this={wide ? "header" : "div"}
  class="bar"
  class:wide
  data-band={wide ? "" : undefined}
>
  {#if desk !== null}
    <button
      class="icon-btn"
      type="button"
      aria-label="入力パネル"
      title={panels.tags
        ? "語を選んでいる間は入力パネルを表示します"
        : panels.side
          ? "入力パネルを閉じる"
          : "入力パネルを開く"}
      aria-expanded={panels.sideShown}
      aria-controls="side"
      disabled={panels.tags}
      onclick={() => panels.showSide(!panels.side)}
    >
      <Icon name="panel-left" />
    </button>
    <Segments
      kind="tabs"
      name="tabs"
      label="表示する絵"
      options={VIEWS}
      value={panels.views[desk]}
      onchoose={(view) => (panels.views[desk] = view)}
      controls="pictures"
      disabled={covered}
    />
    <ThumbSizes disabled={covered} />
  {/if}
  {#if wide}{@render status?.()}{/if}
</svelte:element>

<style lang="sass">
  .bar
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-width: 0
    height: var(--bar-h)

    // in the page of a narrow window, above the form of the desk and as wide as its column
    &:not(.wide)
      max-width: 720px
      margin: var(--sp-2) auto 0
      padding: 0 var(--sp-3)

    // one row at the top of a wide window, the page going on under it
    &.wide
      position: sticky
      top: 0
      z-index: 9
      padding: 0 var(--sp-3)
      border-bottom: 1px solid var(--c-border)
      background: var(--c-wash-base)

  // how large the pictures are, at the end of the row
  .bar :global(.sizes)
    margin-left: auto

  .bar :global(.sizes + .status)
    margin-left: var(--sp-2)

  // the narrowest windows hold the three in one row still
  @media (max-width: 359px)
    .bar
      gap: var(--sp-1)

    .bar :global(.tabs button)
      padding: 0 var(--sp-2)
      font-size: var(--fs-xs)
</style>
