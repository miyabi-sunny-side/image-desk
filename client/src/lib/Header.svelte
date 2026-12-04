<script lang="ts">
  import Icon from "./Icon.svelte";
  import ThemeModal from "./ThemeModal.svelte";

  let {
    onkeys,
    screens = [],
    onhome,
    activity = null,
    standing = [],
  }: {
    /** Opens the list of the keys of the page, from the menu: the keys go back to the menu
     * button once it closes. */
    onkeys?: (back: HTMLElement | undefined) => void;
    /** The screens the menu leads to, the one shown marked: those of one `group` together,
     * set apart from the next. */
    screens?: {
      label: string;
      current: boolean;
      onopen: () => void;
      group?: string;
    }[];
    /** Shows the home screen without loading the page anew. */
    onhome?: () => void;
    /** What runs in the background, told beside the menu while it runs. */
    activity?: string | null;
    /** States of the desk that stay until they are changed (the queue held, pictures waiting
     * in the inbox), told there when nothing runs, each leading to where it is changed. */
    standing?: { label: string; onopen: () => void }[];
  } = $props();

  let menuOpen = $state(false);
  let themeOpen = $state(false);
  let menuButton = $state<HTMLButtonElement | undefined>();

  function closeMenu() {
    menuOpen = false;
    menuButton?.focus();
  }

  function openTheme() {
    menuOpen = false;
    themeOpen = true;
  }

  function openKeys() {
    menuOpen = false;
    onkeys?.(menuButton);
  }

  function openScreen(onopen: () => void) {
    menuOpen = false;
    onopen();
  }

  function home(event: MouseEvent) {
    if (
      onhome === undefined ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey
    ) {
      return;
    }
    event.preventDefault();
    onhome();
  }

  function closeTheme() {
    themeOpen = false;
    menuButton?.focus();
  }

  /** The keys left the menu: it closes, and they stay where they went. */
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

<header>
  <a class="title" href="/" onclick={home}>image-desk</a>
  {#if activity !== null}
    <span class="activity" role="status">
      <span class="spinner" aria-hidden="true"></span>{activity}
    </span>
  {:else if standing.length > 0}
    <span class="activity standing" role="status">
      {#each standing as one (one.label)}
        <button class="standing-link" type="button" onclick={one.onopen}
          >{one.label}</button
        >
      {/each}
    </span>
  {/if}
  <div class="menu-wrapper" {onfocusout}>
    <button
      class="icon-btn"
      type="button"
      aria-label="メニュー"
      aria-expanded={menuOpen}
      bind:this={menuButton}
      onclick={() => (menuOpen = !menuOpen)}
    >
      <Icon name="menu" />
    </button>
    {#if menuOpen}
      <button
        class="menu-overlay"
        type="button"
        tabindex="-1"
        aria-label="メニューを閉じる"
        onclick={closeMenu}
      ></button>
      <nav class="menu">
        <button class="menu-item" type="button" onclick={openTheme}>
          テーマ設定
        </button>
        {#if onkeys !== undefined}
          <button class="menu-item" type="button" onclick={openKeys}>
            キー操作
          </button>
        {/if}
        {#each screens as screen, index (screen.label)}
          <button
            class="menu-item"
            class:apart={index === 0 ||
              screen.group !== screens[index - 1].group}
            type="button"
            aria-current={screen.current ? "page" : undefined}
            onclick={() => openScreen(screen.onopen)}
          >
            {screen.label}
          </button>
        {/each}
      </nav>
    {/if}
  </div>
</header>

{#if themeOpen}
  <ThemeModal onclose={closeTheme} />
{/if}

<style lang="sass">
  header
    position: sticky
    top: 0
    z-index: 10
    display: flex
    align-items: center
    justify-content: space-between
    height: var(--header-h)
    padding: 0 var(--sp-3)
    background: var(--c-wash-base)
    border-bottom: 1px solid var(--c-border)

  .title
    font-size: var(--fs-md)
    font-weight: 500
    color: var(--c-on-surface)
    text-decoration: none

  // what runs in the background: no control, told before the menu
  .activity
    display: inline-flex
    align-items: center
    margin-left: auto
    margin-right: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    white-space: nowrap

    .spinner
      width: 0.9rem
      height: 0.9rem

  // what stands, each a quiet link to where it is changed
  .standing
    gap: var(--sp-2)

  .standing-link
    padding: var(--sp-1)
    border: none
    border-radius: var(--radius-sm)
    background: transparent
    color: var(--c-muted)
    font: inherit
    cursor: pointer

    &:hover
      color: var(--c-on-surface)
      text-decoration: underline

  .menu-wrapper
    position: relative
    display: flex
    align-items: center
    align-self: stretch

  .menu-overlay
    position: fixed
    inset: 0
    z-index: 19
    padding: 0
    border: none
    background: transparent
    cursor: default

  .menu
    position: absolute
    top: 100%
    right: 0
    z-index: 20
    display: flex
    flex-direction: column
    min-width: 180px
    overflow: hidden
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)
    background: var(--c-surface-raised)
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)

  .menu-item
    display: block
    width: 100%
    padding: var(--sp-2) var(--sp-3)
    border: none
    background: transparent
    color: var(--c-on-surface)
    font-size: var(--fs-md)
    font-weight: 500
    text-align: left
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &[aria-current="page"]
      box-shadow: inset 2px 0 0 var(--c-accent)

    // a group of screens, set apart from what is before it
    &.apart
      border-top: 1px solid var(--c-border)
</style>
