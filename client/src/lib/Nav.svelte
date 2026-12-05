<script lang="ts">
  // The screens of the page, each one press away: a rail of icons down the left of a wide
  // window; in a narrow one a bar across its top, with the screens in a drawer behind its
  // button. The theme is chosen from either.
  import { tick, type Snippet } from "svelte";

  import Icon from "./Icon.svelte";
  import { PLACES, SETTINGS, type Place } from "./places";
  import { PATHS, TITLES, type Screen } from "./router.svelte";
  import ThemeModal from "./ThemeModal.svelte";
  import { viewport } from "./viewport.svelte";

  let {
    current,
    onopen,
    onhome,
    inbox = 0,
    wide = viewport.wide,
    status,
  }: {
    /** The screen shown. */
    current: Screen;
    /** Shows a screen without loading the page anew. */
    onopen: (screen: Screen) => void;
    /** Shows the home screen without loading the page anew. */
    onhome?: () => void;
    /** How many pictures wait in the inbox. */
    inbox?: number;
    /** Whether the window is wide: the rail, not the bar and its drawer. */
    wide?: boolean;
    /** What the bar of a narrow window tells at its end. */
    status?: Snippet;
  } = $props();

  let menuOpen = $state(false);
  let themeOpen = $state(false);
  let menuButton = $state<HTMLButtonElement | undefined>();
  let menu = $state<HTMLElement | undefined>();
  /** What opened the choice of the theme: the keys go back to it. */
  let themeOpener: HTMLElement | null = null;

  /** What a screen is called where it is read out, with what waits there. */
  function named(place: Place): string {
    const title = TITLES[place.screen];
    return place.screen === "inbox" && inbox > 0
      ? `${title}（${inbox}）`
      : title;
  }

  /** Shows what a link leads to without loading the page anew. A click with a modifier, or
   * of another button, stays the browser's (a new tab, a new window). */
  function follow(event: MouseEvent, show: (() => void) | undefined) {
    if (
      show === undefined ||
      event.button !== 0 ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey ||
      event.altKey
    ) {
      return;
    }
    event.preventDefault();
    menuOpen = false;
    show();
  }

  async function openMenu() {
    menuOpen = true;
    await tick();
    (
      menu?.querySelector<HTMLElement>('[aria-current="page"]') ??
      menu?.querySelector<HTMLElement>("a, button")
    )?.focus();
  }

  function closeMenu() {
    menuOpen = false;
    menuButton?.focus();
  }

  function openTheme(event: MouseEvent) {
    themeOpener = menuOpen
      ? (menuButton ?? null)
      : (event.currentTarget as HTMLElement);
    menuOpen = false;
    themeOpen = true;
  }

  function closeTheme() {
    themeOpen = false;
    themeOpener?.focus();
    themeOpener = null;
  }

  /** The keys left the drawer: it closes, and they stay where they went. */
  function onfocusout(event: FocusEvent) {
    const wrapper = event.currentTarget as HTMLElement;
    const to = event.relatedTarget;
    if (menuOpen && to instanceof Node && !wrapper.contains(to)) {
      menuOpen = false;
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (menuOpen && event.key === "Escape") {
      event.preventDefault();
      closeMenu();
    }
  }
</script>

<svelte:window {onkeydown} />

{#snippet link(place: Place, row: boolean)}
  <a
    class={row ? "row" : "item"}
    href={PATHS[place.screen]}
    aria-label={named(place)}
    title={row ? undefined : named(place)}
    aria-current={current === place.screen ? "page" : undefined}
    onclick={(event) => follow(event, () => onopen(place.screen))}
  >
    <Icon name={place.icon} />
    <span class="word">{row ? TITLES[place.screen] : place.short}</span>
    {#if place.screen === "inbox" && inbox > 0}
      <span class="count" aria-hidden="true">{inbox}</span>
    {/if}
  </a>
{/snippet}

{#if wide}
  <nav class="rail" aria-label="画面">
    <a
      class="brand"
      href="/"
      aria-label="image-desk"
      title="image-desk"
      onclick={(event) => follow(event, onhome)}
    >
      <img src="/favicon.svg" alt="" width="36" height="36" />
    </a>
    {#each PLACES as group (group[0].screen)}
      <ul>
        {#each group as place (place.screen)}
          <li>{@render link(place, false)}</li>
        {/each}
      </ul>
    {/each}
    <ul class="foot">
      <li>
        <button class="item" type="button" onclick={openTheme}>
          <Icon name="moon" />
          <span class="word">テーマ</span>
        </button>
      </li>
      <li>{@render link(SETTINGS, false)}</li>
    </ul>
  </nav>
{:else}
  <header class="topbar" data-band>
    <div class="menu-wrapper" {onfocusout}>
      <button
        class="icon-btn"
        type="button"
        aria-label="メニュー"
        aria-expanded={menuOpen}
        aria-controls="menu"
        bind:this={menuButton}
        onclick={() => (menuOpen ? closeMenu() : void openMenu())}
      >
        <Icon name="menu" />
      </button>
      {#if menuOpen}
        <button
          class="scrim"
          type="button"
          tabindex="-1"
          aria-label="メニューを閉じる"
          onclick={closeMenu}
        ></button>
        <nav class="menu" id="menu" aria-label="メニュー" bind:this={menu}>
          {#each PLACES as group (group[0].screen)}
            <ul>
              {#each group as place (place.screen)}
                <li>{@render link(place, true)}</li>
              {/each}
            </ul>
          {/each}
          <ul>
            <li>
              <button class="row" type="button" onclick={openTheme}>
                <Icon name="moon" />
                <span class="word">テーマ</span>
              </button>
            </li>
            <li>{@render link(SETTINGS, true)}</li>
          </ul>
        </nav>
      {/if}
    </div>
    <a class="brand" href="/" onclick={(event) => follow(event, onhome)}>
      <img src="/favicon.svg" alt="" width="28" height="28" />
      <span class="name">image-desk</span>
    </a>
    {@render status?.()}
  </header>
{/if}

{#if themeOpen}
  <ThemeModal onclose={closeTheme} />
{/if}

<style lang="sass">
  ul
    display: flex
    flex-direction: column
    gap: 2px
    margin: 0
    padding: 0
    list-style: none

  // the rail: as high as the window, its groups set apart by a line, the theme and the
  // settings at its foot
  .rail
    position: fixed
    inset: 0 auto 0 0
    z-index: 10
    display: flex
    flex-direction: column
    width: var(--rail-w)
    padding: var(--sp-2) 6px
    overflow-y: auto
    scrollbar-width: none
    border-right: 1px solid var(--c-border)
    background: var(--c-wash-base)

    .brand
      display: flex
      flex-shrink: 0
      justify-content: center
      margin-bottom: var(--sp-1)
      padding: var(--sp-1) 0
      border-radius: var(--radius-md)

    ul
      flex-shrink: 0

    ul + ul
      margin-top: var(--sp-1)
      padding-top: var(--sp-1)
      border-top: 1px solid var(--c-border)

    .foot
      margin-top: auto

  .brand img
    display: block

  // an icon over its word
  .item
    position: relative
    display: flex
    flex-direction: column
    align-items: center
    justify-content: center
    gap: 2px
    width: 100%
    height: 44px
    padding: 0
    border: none
    border-radius: var(--radius-md)
    background: transparent
    color: var(--c-muted)
    font: inherit
    font-size: var(--fs-xs)
    line-height: 1.2
    text-decoration: none
    white-space: nowrap
    cursor: pointer

    :global(.icon)
      width: 20px
      height: 20px

    &:hover
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    // within the rail: its edge would cut a ring drawn outside
    &:focus-visible
      outline-offset: -2px

    // the screen shown: a line of the accent at the rail's edge, and its own face
    &[aria-current="page"]
      background: var(--c-accent-subtle)
      color: var(--c-accent-text)
      font-weight: 600

      &::before
        content: ""
        position: absolute
        top: var(--sp-2)
        bottom: var(--sp-2)
        left: -6px
        width: 3px
        border-radius: 0 var(--radius-sm) var(--radius-sm) 0
        background: var(--c-accent)

    .count
      position: absolute
      top: 2px
      right: 6px

  // how many wait: a number on the accent
  .count
    min-width: 18px
    padding: 0 var(--sp-1)
    border-radius: var(--radius-full)
    background: var(--c-accent)
    color: var(--c-on-accent)
    font-size: var(--fs-xs)
    font-weight: 600
    line-height: 18px
    text-align: center

  // the bar of a narrow window: the button of the drawer, the name, and what is told
  .topbar
    position: sticky
    top: 0
    z-index: 10
    display: flex
    align-items: center
    gap: var(--sp-2)
    height: var(--band-h)
    padding: 0 var(--sp-3)
    border-bottom: 1px solid var(--c-border)
    background: var(--c-wash-base)

    .brand
      display: flex
      flex-shrink: 0
      align-items: center
      gap: var(--sp-2)
      color: var(--c-on-surface)
      font-size: var(--fs-md)
      font-weight: 600
      text-decoration: none

  // the narrowest windows keep what is told beside the name whole
  @media (max-width: 359px)
    .topbar
      gap: var(--sp-1)
      padding: 0 var(--sp-2)

      .brand
        gap: var(--sp-1)

  .menu-wrapper
    display: flex
    flex-shrink: 0

  .scrim
    position: fixed
    inset: 0
    z-index: 19
    padding: 0
    border: none
    background: var(--c-scrim)
    cursor: default

  // the drawer: from the left edge, over the page
  .menu
    position: fixed
    inset: 0 auto 0 0
    z-index: 20
    display: flex
    flex-direction: column
    width: min(280px, calc(100vw - 48px))
    padding: var(--sp-1) var(--sp-2)
    overflow-y: auto
    border-right: 1px solid var(--c-border)
    border-radius: 0 var(--radius-lg) var(--radius-lg) 0
    background: var(--c-surface-raised)
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)
    animation: slide 150ms ease-out

    ul + ul
      margin-top: var(--sp-1)
      padding-top: var(--sp-1)
      border-top: 1px solid var(--c-border)

  @keyframes slide
    from
      transform: translateX(-100%)

  // an icon before its name
  .row
    display: flex
    align-items: center
    gap: var(--sp-3)
    width: 100%
    min-height: 44px
    padding: 0 var(--sp-3)
    border: none
    border-radius: var(--radius-sm)
    background: transparent
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-md)
    font-weight: 500
    text-align: left
    text-decoration: none
    cursor: pointer

    .word
      flex: 1

    &:hover
      background: var(--c-hover-1)

    &:focus-visible
      outline-offset: -2px

    &[aria-current="page"]
      background: var(--c-accent-subtle)
      box-shadow: inset 3px 0 0 var(--c-accent)
      color: var(--c-accent-text)
      font-weight: 600
</style>
