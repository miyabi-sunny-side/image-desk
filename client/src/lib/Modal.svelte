<script lang="ts">
  import type { Snippet } from "svelte";

  import { scrollCues } from "./cues";
  import Icon from "./Icon.svelte";
  import { portal } from "./portal";

  let {
    title,
    onclose,
    children,
    footer,
    size = "narrow",
  }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    /** What keeps or calls off what the dialog holds: below what scrolls, never over it. */
    footer?: Snippet;
    /** How wide it is: a dialog of a few controls, one that shows a picture beside them, as
     * wide as a picture beside them (`fit`), or the width of the window (`full`). */
    size?: "narrow" | "wide" | "fit" | "full";
  } = $props();

  let scrim = $state<HTMLElement | undefined>();
  let dialog = $state<HTMLElement | undefined>();

  /** The controls of the dialog the keys can be on, in order. */
  function controls(): HTMLElement[] {
    return dialog === undefined
      ? []
      : [
          ...dialog.querySelectorAll<HTMLElement>(
            "button, a[href], input, select, textarea, summary, [tabindex='0']",
          ),
        ].filter(
          // what Tab does not stop on is not where it goes round
          (element) => !element.matches(":disabled") && element.tabIndex >= 0,
        );
  }

  // Move scrim and dialog to document.body before focusing so reparenting never blurs them.
  $effect(() => {
    if (scrim === undefined || dialog === undefined) {
      return;
    }
    const mountedScrim = portal(scrim);
    const mountedDialog = portal(dialog);
    const autofocus = dialog.querySelector<HTMLElement>("[data-autofocus]");
    (autofocus ?? controls()[0] ?? dialog).focus();
    return () => {
      mountedDialog.destroy();
      mountedScrim.destroy();
    };
  });

  /** Whether this is the dialog on top: only that one answers the keys. */
  function topmost(): boolean {
    const open = document.querySelectorAll('[aria-modal="true"]');
    return open[open.length - 1] === dialog;
  }

  function onkeydown(event: KeyboardEvent) {
    // a key a field in it has used (a list of candidates closed or chosen from) is its
    if (!topmost() || event.defaultPrevented) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
      return;
    }
    if (event.key !== "Tab" || !dialog) {
      return;
    }
    const focusables = controls();
    if (focusables.length === 0) {
      return;
    }
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement;
    // the keys stay in the dialog, also when what held them went away
    const outside = active === null || !dialog.contains(active);
    if (event.shiftKey && (outside || active === first || active === dialog)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (outside || active === last)) {
      event.preventDefault();
      first.focus();
    }
  }
</script>

<svelte:window {onkeydown} />

<button
  class="scrim"
  type="button"
  aria-label="閉じる"
  bind:this={scrim}
  onclick={onclose}
></button>
<div
  class="modal {size}"
  class:footed={footer !== undefined}
  role="dialog"
  aria-modal="true"
  aria-label={title}
  tabindex="-1"
  bind:this={dialog}
>
  <div class="modal-head">
    <h2>{title}</h2>
    <button
      class="icon-btn"
      type="button"
      aria-label="閉じる"
      onclick={onclose}
    >
      <Icon name="x" />
    </button>
  </div>
  {#if footer === undefined}
    {@render children()}
  {:else}
    <div class="modal-body" use:scrollCues>
      <div class="cue top" aria-hidden="true"></div>
      {@render children()}
      <div class="cue bottom" aria-hidden="true"></div>
    </div>
    <div class="modal-foot">{@render footer()}</div>
  {/if}
</div>

<style lang="sass">
  .scrim
    position: fixed
    inset: 0
    z-index: 20
    padding: 0
    border: none
    background: var(--c-scrim)
    cursor: default

  .modal
    position: fixed
    z-index: 20
    top: 50%
    left: 50%
    transform: translate(-50%, -50%)
    width: min(360px, calc(100vw - 32px))
    max-height: 80dvh
    overflow-y: auto
    padding: var(--sp-4)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)
    background: var(--c-surface-raised)
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)

    // the dialog holds the keys when nothing in it does: it is no control to ring
    &:focus-visible
      outline: none

    &.wide
      width: min(760px, calc(100vw - 32px))

    &.full
      width: min(1240px, calc(100vw - 32px))

    // as wide as what it shows, in a wide window
    &.fit
      width: calc(100vw - 32px)

      @media (min-width: 761px)
        // centred between both sides, so that all of the window is there to fit into
        left: 0
        right: 0
        margin-inline: auto
        transform: translateY(-50%)
        width: fit-content
        max-width: min(1240px, calc(100vw - 32px))

  // a dialog with a foot: what it holds scrolls within, ending above the foot
  .modal.footed
    display: flex
    flex-direction: column
    overflow: hidden

  .modal-body
    flex: 0 1 auto
    min-height: 0
    overflow-y: auto
    // the ring of the keys is not cut at its sides
    margin: 0 calc(var(--sp-1) * -1)
    padding: 0 var(--sp-1) var(--sp-1)

  .modal-foot
    flex: none
    display: flex
    flex-wrap: wrap
    justify-content: flex-end
    gap: var(--sp-2)
    margin-top: var(--sp-3)
    padding-top: var(--sp-3)
    border-top: 1px solid var(--c-border)

  .modal-head
    flex: none
    display: flex
    align-items: center
    justify-content: space-between
    margin-bottom: var(--sp-3)

    h2
      margin: 0
      overflow: hidden
      text-overflow: ellipsis
      white-space: nowrap
      font-size: var(--fs-xl)
      font-weight: 600
      line-height: 1.3
</style>
