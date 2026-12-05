<script lang="ts">
  // The bar over a desk: what shows the form or puts it away, which pictures are shown beside
  // it, and how large; at its end, in a wide window, what the page tells of the desk. On the
  // other screens of a wide window it is there only while something is told.
  import type { Snippet } from "svelte";

  import Icon from "./Icon.svelte";
  import { panels, type Desk, type View } from "./panels.svelte";
  import { THUMB_SIZES, thumbs, type ThumbSize } from "./thumbs.svelte";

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

  const VIEWS: { view: View; label: string }[] = [
    { view: "feed", label: "候補フィード" },
    { view: "shelf", label: "最近の棚" },
  ];
  const SIZE_NAMES: Record<ThumbSize, string> = {
    s: "小さく",
    m: "中くらいに",
    l: "大きく",
  };

  /** The words by their categories take the place of the pictures in a wide window: what
   * chooses among the pictures waits until they close. */
  const covered = $derived(wide && panels.tags);

  /** ← → Home End among the choices of a row choose the one moved to, and put the keys on
   * it. */
  function among<T>(
    event: KeyboardEvent,
    all: readonly T[],
    now: T,
    choose: (to: T) => void,
  ) {
    const at = all.indexOf(now);
    const to =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? (at + 1) % all.length
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? (at - 1 + all.length) % all.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? all.length - 1
              : null;
    if (to === null) {
      return;
    }
    event.preventDefault();
    choose(all[to]);
    const row = (event.currentTarget as HTMLElement).parentElement;
    row?.querySelectorAll<HTMLElement>("button")[to]?.focus();
  }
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
      title={covered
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
    <div class="segments tabs" role="tablist" aria-label="表示する絵">
      {#each VIEWS as one (one.view)}
        <button
          type="button"
          role="tab"
          id="tab-{one.view}"
          aria-selected={panels.views[desk] === one.view}
          aria-controls="pictures"
          tabindex={panels.views[desk] === one.view ? 0 : -1}
          disabled={covered}
          onclick={() => (panels.views[desk] = one.view)}
          onkeydown={(event) =>
            among(
              event,
              VIEWS.map((each) => each.view),
              panels.views[desk],
              (to) => (panels.views[desk] = to),
            )}>{one.label}</button
        >
      {/each}
    </div>
    <div class="segments sizes" role="radiogroup" aria-label="絵の大きさ">
      {#each THUMB_SIZES as size (size)}
        <button
          type="button"
          role="radio"
          aria-checked={thumbs.size === size}
          title={SIZE_NAMES[size]}
          tabindex={thumbs.size === size ? 0 : -1}
          disabled={covered}
          onclick={() => thumbs.choose(size)}
          onkeydown={(event) =>
            among(event, THUMB_SIZES, thumbs.size, (to) => thumbs.choose(to))}
          >{size.toUpperCase()}</button
        >
      {/each}
    </div>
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

  .icon-btn:disabled
    opacity: 0.5
    cursor: default

    &:hover
      background: transparent

  // choices side by side in one frame, the one in use raised and underlined
  .segments
    display: flex
    flex-shrink: 0
    padding: 2px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-input)

    button
      min-height: 28px
      padding: 0 var(--sp-3)
      border: none
      border-radius: var(--radius-sm)
      background: transparent
      color: var(--c-muted)
      font: inherit
      font-size: var(--fs-sm)
      font-weight: 500
      line-height: 1.2
      white-space: nowrap
      cursor: pointer

      &:hover:not(:disabled)
        color: var(--c-on-surface)

      &:disabled
        opacity: 0.5
        cursor: default

      &:focus-visible
        outline-offset: -2px

      &[aria-selected="true"], &[aria-checked="true"]
        background: var(--c-surface-raised)
        box-shadow: inset 0 -2px 0 var(--c-accent)
        color: var(--c-on-surface)
        font-weight: 600

  .sizes
    margin-left: auto

    button
      min-width: 28px
      padding: 0 var(--sp-1)

  .sizes + :global(.status)
    margin-left: var(--sp-2)

  // the narrowest windows hold the three in one row still
  @media (max-width: 359px)
    .bar
      gap: var(--sp-1)

    .tabs button
      padding: 0 var(--sp-2)
      font-size: var(--fs-xs)
</style>
