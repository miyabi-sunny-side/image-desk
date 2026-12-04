<script lang="ts">
  // A prompt of the gacha form: what is written stays the truth. The item being typed is looked
  // up (`GET /api/tags/suggest`) and its candidates open by the caret; one chosen takes the
  // place of what was typed. The weight of the item at the caret goes up and down by keys.
  // Ctrl+Enter (drawing) and Escape with no list open are the page's, and pass through.
  import { tick } from "svelte";

  import { completions, type Completion } from "./api";
  import { caretPoint } from "./caret";
  import { completing } from "./keys";
  import { onMac } from "./platform";
  import {
    confirmed,
    fragment,
    placed,
    reweighed,
    type Edit,
    type Fragment,
  } from "./prompting";
  import { slotName } from "./slots";
  import { postCount } from "./words";

  let {
    id,
    label,
    value = $bindable(""),
    rows = 3,
    error,
    element = $bindable(null),
  }: {
    id: string;
    label: string;
    value?: string;
    rows?: number;
    error?: string;
    element?: HTMLTextAreaElement | null;
  } = $props();

  const mac = onMac();
  const listId = $derived(`${id}-candidates`);

  let found = $state<Completion[]>([]);
  let at = $state(0);
  let open = $state(false);
  let place = $state<{ left: number; top: number } | null>(null);
  let list = $state<HTMLElement | undefined>();
  /** The item the candidates are of. */
  let typed: Fragment | null = null;
  /** An item whose list was closed or chosen from: it does not open again as it is. */
  let letBe: { start: number; query: string } | null = null;
  /** Counts the lookups: an answer to an older one is let go. */
  let asked = 0;
  let asking: AbortController | null = null;

  function close() {
    asking?.abort();
    asked += 1;
    open = false;
    found = [];
    place = null;
  }

  /** Looks up the item at the caret, unless nothing is typed of one or it was let be. */
  function lookup() {
    if (element === null || element.selectionStart !== element.selectionEnd) {
      close();
      return;
    }
    // the field's own: the binding may take the input after this
    const item = fragment(element.value, element.selectionStart);
    if (
      item === null ||
      (letBe !== null &&
        letBe.start === item.start &&
        letBe.query === item.query)
    ) {
      close();
      return;
    }
    letBe = null;
    void ask(item);
  }

  async function ask(item: Fragment) {
    asking?.abort();
    const mine = new AbortController();
    asking = mine;
    asked += 1;
    const turn = asked;
    let answer: Completion[];
    try {
      answer = await completions(item.query, mine.signal);
    } catch {
      return;
    }
    // what was typed meanwhile was asked about after it
    if (turn !== asked) {
      return;
    }
    if (answer.length === 0) {
      close();
      return;
    }
    typed = item;
    found = answer;
    at = 0;
    open = true;
    await tick();
    position();
  }

  /** Puts the list by the caret of the item, within the window. */
  function position() {
    if (!open || element === null || typed === null || list === undefined) {
      return;
    }
    const caret = caretPoint(element, typed.start);
    place = placed(
      caret,
      { width: list.offsetWidth, height: list.offsetHeight },
      { width: window.innerWidth, height: window.innerHeight },
    );
  }

  /** Makes `edit` as typing would, so that the browser's undo takes it back. */
  function make(edit: Edit) {
    if (element === null) {
      return;
    }
    element.focus();
    element.setSelectionRange(edit.from, edit.to);
    const typedIn =
      typeof document.execCommand === "function" &&
      document.execCommand("insertText", false, edit.insert);
    if (!typedIn) {
      element.setRangeText(edit.insert, edit.from, edit.to, "end");
      element.dispatchEvent(new Event("input", { bubbles: true }));
    }
    element.setSelectionRange(edit.caret, edit.caret);
  }

  function choose(candidate: Completion) {
    if (typed === null) {
      return;
    }
    if (element === null) {
      return;
    }
    const edit = confirmed(element.value, typed, candidate.insert);
    // the item written does not open the list again as it is
    letBe = { start: edit.from, query: candidate.insert.trim() };
    close();
    make(edit);
    close();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.keyCode === 229) {
      return;
    }
    const act = completing(event, open, mac);
    if (act === null) {
      return;
    }
    event.preventDefault();
    switch (act) {
      case "next":
      case "previous":
        at = (at + (act === "next" ? 1 : -1) + found.length) % found.length;
        document
          .getElementById(`${id}-option-${at}`)
          ?.scrollIntoView?.({ block: "nearest" });
        return;
      case "choose":
        choose(found[at]);
        return;
      case "close":
        if (typed !== null) {
          letBe = { start: typed.start, query: typed.query };
        }
        close();
        return;
      case "heavier":
      case "lighter": {
        if (element === null) {
          return;
        }
        const edit = reweighed(
          element.value,
          element.selectionStart,
          act === "heavier" ? 1 : -1,
        );
        if (edit !== null) {
          letBe = null;
          close();
          make(edit);
          close();
        }
        return;
      }
    }
  }

  /** The caret moved without typing: the item it is in is looked up anew. */
  function onkeyup(event: KeyboardEvent) {
    if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) {
      lookup();
    }
  }

  function describe(candidate: Completion): string {
    return candidate.kind === "set" ? candidate.insert : (candidate.ja ?? "");
  }
</script>

<svelte:window onscroll={position} onresize={position} />

<div class="field">
  <label class="label" for={id}>{label}</label>
  <textarea
    {id}
    {rows}
    bind:value
    bind:this={element}
    spellcheck="false"
    role="combobox"
    aria-autocomplete="list"
    aria-expanded={open}
    aria-controls={listId}
    aria-activedescendant={open ? `${id}-option-${at}` : undefined}
    aria-invalid={error === undefined ? undefined : "true"}
    aria-describedby={error === undefined ? undefined : `${id}-error`}
    oninput={lookup}
    onclick={lookup}
    {onkeydown}
    {onkeyup}
    onscroll={position}
    onblur={close}></textarea>
  {#if open}
    <ul
      class="candidates"
      id={listId}
      role="listbox"
      aria-label="{label}の候補"
      bind:this={list}
      style:left={place === null ? undefined : `${place.left}px`}
      style:top={place === null ? undefined : `${place.top}px`}
      style:visibility={place === null ? "hidden" : undefined}
    >
      {#each found as candidate, index (`${candidate.kind}:${candidate.kind === "set" ? candidate.id : candidate.name}`)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="{id}-option-{index}"
          role="option"
          aria-selected={index === at}
          data-kind={candidate.kind}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => choose(candidate)}
        >
          {#if candidate.kind === "set"}
            <span class="mark">[SET]</span>
            <span class="name">{candidate.label}</span>
          {:else}
            <span class="name">{candidate.insert}</span>
          {/if}
          <span class="ja">{describe(candidate)}</span>
          {#if candidate.kind === "tag"}
            <span class="about">
              <span class="slot">{slotName(candidate.slot)}</span>
              <span class="posts">{postCount(candidate.posts)}</span>
            </span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if error !== undefined}
    <p class="error" id="{id}-error">{error}</p>
  {/if}
</div>

<style lang="sass">
  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  textarea
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit
    line-height: 1.5
    resize: vertical

    &:focus-visible
      border-color: var(--c-accent)

    &[aria-invalid="true"]
      border-color: var(--c-danger)

  // the candidates by the caret, within the window (DESIGN.md, 語を探す欄)
  .candidates
    position: fixed
    z-index: 15
    width: min(420px, calc(100vw - 16px))
    max-height: min(320px, 50dvh)
    margin: 0
    padding: var(--sp-1) 0
    overflow-y: auto
    list-style: none
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)

  li
    display: flex
    align-items: baseline
    gap: var(--sp-2)
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    cursor: pointer

    &[aria-selected="true"]
      background: var(--c-hover-1)
      box-shadow: inset 2px 0 0 var(--c-accent)

  .mark
    flex-shrink: 0
    color: var(--c-accent)
    font-size: var(--fs-xs)
    font-weight: 600

  .name
    flex-shrink: 0
    max-width: 55%
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap
    font-size: var(--fs-md)

  .ja
    flex: 1
    min-width: 0
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .about
    display: flex
    flex-shrink: 0
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .posts
    font-variant-numeric: tabular-nums

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
