<script lang="ts">
  // The menu that opens on a picture: its choices where it was asked for, back from the
  // window's right and bottom edges and never out of the window (contextMenu.ts), over the page
  // and what stands on it. The keys begin on the first choice that can be done and go through
  // them by ↑ ↓ (j k) and Home End. It closes once a choice is done, by Esc, by a press outside
  // it, and when the page scrolls or the window changes its size.
  import { menuKeyAction, type Choice } from "./actionMenu";
  import ChoiceItems from "./ChoiceItems.svelte";
  import { placeMenu, type Point } from "./contextMenu";
  import { portal } from "./portal";

  let {
    label,
    at,
    choices,
    onclose,
  }: {
    label: string;
    /** Where it was asked for, in the window. */
    at: Point;
    choices: Choice[];
    /** Closes it; `back` when the keys go back to where it was asked for. */
    onclose: (back: boolean) => void;
  } = $props();

  let list = $state<HTMLElement | null | undefined>();
  let placed = $state<ReturnType<typeof placeMenu> | null>(null);

  function items(): HTMLElement[] {
    return [...(list?.querySelectorAll<HTMLElement>("button") ?? [])];
  }

  // laid out once its size is known, the keys on the first choice that can be done
  $effect(() => {
    if (list == null) {
      return;
    }
    // as it is drawn, to the part of a pixel
    const box = list.getBoundingClientRect();
    placed = placeMenu(
      at.x,
      at.y,
      box.width,
      box.height,
      window.innerWidth,
      window.innerHeight,
    );
    (
      items().find((one) => one.getAttribute("aria-disabled") !== "true") ??
      list
    ).focus({ preventScroll: true });
  });

  /** Whether `event` came about within the menu. */
  function within(event: Event): boolean {
    return (
      event.target instanceof Node && list?.contains(event.target) === true
    );
  }

  /** Whether `target` is (or sits inside) another focusable control so clicking it should
   * let focus move there rather than snapping focus back to the cell that opened the menu. */
  function focusableTarget(target: EventTarget | null): boolean {
    if (!(target instanceof Element)) {
      return false;
    }
    if (
      target.closest(
        'button:not(:disabled), a[href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), summary, [tabindex]:not([tabindex="-1"]), [contenteditable="true"], [contenteditable=""]',
      ) !== null
    ) {
      return true;
    }
    const label = target.closest("label");
    const control = label?.control as HTMLInputElement | null | undefined;
    return control != null && !control.disabled;
  }

  $effect(() => {
    const away = (event: Event) => {
      // what scrolls within the menu, and a press on it, are its own
      if (!within(event)) {
        const back =
          event.type === "pointerdown" ? !focusableTarget(event.target) : true;
        onclose(back);
      }
    };
    document.addEventListener("pointerdown", away, true);
    window.addEventListener("scroll", away, true);
    window.addEventListener("resize", away);
    return () => {
      document.removeEventListener("pointerdown", away, true);
      window.removeEventListener("scroll", away, true);
      window.removeEventListener("resize", away);
    };
  });

  /** A choice is done from where the menu was asked for, so that a dialog it opens gives the
   * keys back there. */
  function choose(choice: Choice) {
    onclose(true);
    choice.run();
  }

  /** The keys left the menu: it closes. They stay where they went, or go back where they
   * went nowhere. */
  function onfocusout(event: FocusEvent) {
    const to = event.relatedTarget;
    if (!(to instanceof Node && list?.contains(to) === true)) {
      onclose(to === null);
    }
  }

  function onkeydown(event: KeyboardEvent) {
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
      onclose(true);
    } else if (act.kind === "tab") {
      // the keys go on from the picture
      onclose(true);
    } else if (act.kind === "block") {
      // what is around stays where it is while choosing
      event.preventDefault();
    }
  }
</script>

<ul
  class="context-menu choice-list"
  role="menu"
  aria-label={label}
  tabindex="-1"
  use:portal
  bind:this={list}
  {onkeydown}
  {onfocusout}
  oncontextmenu={(event) => event.preventDefault()}
  style:left="{placed?.left ?? at.x}px"
  style:top="{placed?.top ?? at.y}px"
  style:max-height={placed === null ? undefined : `${placed.maxHeight}px`}
>
  <ChoiceItems {choices} menu onchoose={choose} />
</ul>

<style lang="sass">
  // as wide as its choices wherever it lies, over the bands, the panels and the dialogs
  .context-menu
    position: fixed
    z-index: 25
    width: max-content

    // it holds the keys when no choice can: it is no control to ring
    &:focus-visible
      outline: none
</style>
