<script lang="ts">
  // A field that finds tags as they are typed (`GET /api/tags/suggest`) and lets one be chosen
  // by the keys or the pointer: the arrows move among the candidates, Enter chooses (not while
  // an IME composes), Escape closes the list.
  import { suggestTags, type Suggestion } from "./api";

  let {
    id,
    label,
    onchoose,
  }: {
    id: string;
    label: string;
    /** The tag chosen, by its name. */
    onchoose: (name: string) => void;
  } = $props();

  /** How long typing rests before the desk is asked, in milliseconds. */
  const REST = 150;

  let typed = $state("");
  let found = $state<Suggestion[]>([]);
  let at = $state(-1);
  let open = $state(false);
  let failed = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | null = null;
  let asking: AbortController | null = null;

  const listId = $derived(`${id}-list`);

  function oninput() {
    if (timer !== null) {
      clearTimeout(timer);
    }
    timer = setTimeout(() => void ask(typed), REST);
  }

  async function ask(text: string) {
    asking?.abort();
    if (text.trim() === "") {
      found = [];
      open = false;
      return;
    }
    const mine = new AbortController();
    asking = mine;
    try {
      // the overrides are of tags: the prompt sets a search finds are left out
      found = (await suggestTags(text, mine.signal)).filter(
        (one) => one.kind === "tag",
      );
      failed = null;
      at = found.length > 0 ? 0 : -1;
      open = true;
    } catch (error) {
      if (!mine.signal.aborted) {
        failed = error instanceof Error ? error.message : String(error);
      }
    }
  }

  function choose(suggestion: Suggestion) {
    open = false;
    found = [];
    typed = "";
    onchoose(suggestion.name);
  }

  function onkeydown(event: KeyboardEvent) {
    // what an IME composes is its own, Enter included
    if (event.isComposing || event.keyCode === 229) {
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (found.length === 0) {
        return;
      }
      event.preventDefault();
      open = true;
      const step = event.key === "ArrowDown" ? 1 : -1;
      at = (at + step + found.length) % found.length;
    } else if (event.key === "Enter") {
      if (open && at >= 0 && found[at] !== undefined) {
        event.preventDefault();
        choose(found[at]);
      }
    } else if (event.key === "Escape" && open) {
      // the list closes; a second Escape is the page's
      event.preventDefault();
      event.stopPropagation();
      open = false;
    }
  }

  function describe(suggestion: Suggestion): string {
    const ja = suggestion.ja ?? "";
    const reading =
      suggestion.reading !== null && suggestion.reading !== ja
        ? `（${suggestion.reading}）`
        : "";
    return `${ja}${reading}`;
  }
</script>

<div class="search">
  <label class="label" for={id}>{label}</label>
  <input
    {id}
    type="search"
    role="combobox"
    autocomplete="off"
    spellcheck="false"
    aria-autocomplete="list"
    aria-expanded={open}
    aria-controls={listId}
    aria-activedescendant={open && at >= 0 ? `${id}-option-${at}` : undefined}
    bind:value={typed}
    {oninput}
    {onkeydown}
    onblur={() => (open = false)}
  />
  {#if open}
    <ul class="list" id={listId} role="listbox" aria-label={label}>
      {#each found as suggestion, index (suggestion.name)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="{id}-option-{index}"
          role="option"
          aria-selected={index === at}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => choose(suggestion)}
        >
          <span class="name">{suggestion.name}</span>
          <span class="ja">{describe(suggestion)}</span>
          {#if suggestion.overridden}
            <span class="own">上書き済み</span>
          {/if}
        </li>
      {:else}
        <li
          class="none"
          role="option"
          aria-selected="false"
          aria-disabled="true"
        >
          見つかりません
        </li>
      {/each}
    </ul>
  {/if}
  {#if failed !== null}
    <p class="error" role="alert">探せませんでした: {failed}</p>
  {/if}
</div>

<style lang="sass">
  .search
    position: relative
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  input
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:focus-visible
      border-color: var(--c-accent)

  .list
    position: absolute
    top: 100%
    left: 0
    right: 0
    z-index: 5
    margin: var(--sp-1) 0 0
    padding: var(--sp-1) 0
    max-height: min(60dvh, 360px)
    overflow-y: auto
    list-style: none
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)

  li
    display: flex
    flex-wrap: wrap
    align-items: baseline
    gap: 0 var(--sp-2)
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    cursor: pointer

    &[aria-selected="true"]
      background: var(--c-hover-1)
      box-shadow: inset 2px 0 0 var(--c-accent)

    &.none
      color: var(--c-muted)
      cursor: default

  .name
    font-size: var(--fs-md)

  .ja
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .own
    color: var(--c-accent-text)
    font-size: var(--fs-xs)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
