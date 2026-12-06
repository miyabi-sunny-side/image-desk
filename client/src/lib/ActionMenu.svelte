<script lang="ts">
  // One button for what is done with pictures elsewhere: pressed (or ↓ ↑ on it), its choices
  // open below it, gone through by ↑ ↓ (j k) and Home End, and closed by Esc, the keys back on
  // the button. A choice that cannot be done stays in its place, with why.
  import { tick } from "svelte";

  import { menuKeyAction, type Choice } from "./actionMenu";
  import ChoiceItems from "./ChoiceItems.svelte";
  import Icon from "./Icon.svelte";

  let {
    label,
    id,
    choices,
    icon,
  }: {
    label: string;
    id: string;
    choices: Choice[];
    /** The icon the button shows in the place of its name, which is read out still. */
    icon?: string;
  } = $props();

  let open = $state(false);
  let button = $state<HTMLButtonElement | null | undefined>();
  let list = $state<HTMLElement | null | undefined>();

  function items(): HTMLElement[] {
    return [...(list?.querySelectorAll<HTMLElement>("button") ?? [])];
  }

  /** Where the choices open: below the button, or above it where the window has no room
   * below (a bar at its foot); at the button's left, or its right near the window's edge; and
   * as high as the room lets them be, scrolling within. */
  let up = $state(false);
  let right = $state(false);
  let room = $state<number | null>(null);

  function place() {
    if (button == null || list == null) {
      return;
    }
    const at = button.getBoundingClientRect();
    const top =
      document.querySelector("[data-band]")?.getBoundingClientRect().bottom ??
      0;
    const high = list.scrollHeight;
    const below = window.innerHeight - at.bottom - 12;
    const above = at.top - top - 12;
    up = high > below && above > below;
    room = Math.max(120, Math.min(high, up ? above : below));
    right = at.left + list.offsetWidth > window.innerWidth - 8;
  }

  /** Opens the choices, the keys on the one at `at` (-1 the last). */
  async function show(at: number) {
    up = false;
    right = false;
    room = null;
    open = true;
    await tick();
    place();
    items().at(at)?.focus({ preventScroll: true });
  }

  /** Closes the choices; the keys go back to their button. */
  function close() {
    open = false;
    button?.focus();
  }

  /** A choice is done from the button, so that a dialog it opens gives the keys back there. */
  function choose(choice: Choice) {
    close();
    choice.run();
  }

  /** The keys left the choices and their button: they close, and the keys stay where they
   * went. */
  function onfocusout(event: FocusEvent) {
    const to = event.relatedTarget;
    if (
      open &&
      !(to instanceof Node && (event.currentTarget as HTMLElement).contains(to))
    ) {
      open = false;
    }
  }

  function onbuttonkey(event: KeyboardEvent) {
    if (
      event.isComposing ||
      event.keyCode === 229 ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey ||
      event.shiftKey
    ) {
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      void show(event.key === "ArrowDown" ? 0 : -1);
    } else if (event.key === "Escape" && open) {
      event.preventDefault();
      close();
    }
  }

  function onlistkey(event: KeyboardEvent) {
    if (event.keyCode === 229) {
      return;
    }
    const all = items();
    const act = menuKeyAction(
      event,
      all.indexOf(document.activeElement as HTMLElement),
      all.length,
    );
    if (act === null) {
      return;
    }
    if (act.kind === "move") {
      event.preventDefault();
      all[act.to]?.focus();
    } else if (act.kind === "close") {
      event.preventDefault();
      close();
    } else if (act.kind === "block") {
      // what is around stays where it is while choosing
      event.preventDefault();
    }
  }
</script>

<div class="action-menu" {onfocusout}>
  <button
    class={icon === undefined ? "btn compact" : "icon-btn framed"}
    type="button"
    aria-label={icon === undefined ? undefined : label}
    title={icon === undefined ? undefined : label}
    aria-haspopup="true"
    aria-expanded={open}
    aria-controls={id}
    data-menu
    bind:this={button}
    onclick={() => (open ? close() : void show(0))}
    onkeydown={onbuttonkey}
  >
    {#if icon === undefined}
      {label}<Icon name="chevron-down" />
    {:else}
      <Icon name={icon} />
    {/if}
  </button>
  {#if open}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <ul
      class="choices choice-list"
      class:up
      class:right
      {id}
      aria-label={label}
      bind:this={list}
      onkeydown={onlistkey}
      style:max-height={room === null ? undefined : `${room}px`}
    >
      <ChoiceItems {choices} onchoose={choose} />
    </ul>
  {/if}
</div>

<style lang="sass">
  .action-menu
    position: relative

    // an icon alone, as high as the buttons of words beside it
    > .framed
      width: 32px
      height: 32px
      border: 1px solid var(--c-border)
      background: var(--c-surface-raised)

      &:hover
        background: var(--c-hover-1)

      :global(.icon)
        width: 18px
        height: 18px

  // the choices hang from their button, over what is below, as the menu does from its own
  .choices
    position: absolute
    top: calc(100% + 4px)
    left: 0
    z-index: 2

    // above the button, where the window has no room below it
    &.up
      top: auto
      bottom: calc(100% + 4px)

    // ending at the button's right, near the window's edge
    &.right
      left: auto
      right: 0
</style>
