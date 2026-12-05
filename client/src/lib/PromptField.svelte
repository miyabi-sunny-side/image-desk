<script lang="ts">
  // A prompt of the gacha form: what is written stays the truth. The item being typed is looked
  // up (`GET /api/tags/suggest`) and its candidates open under the caret's line, nothing chosen
  // at first; one chosen takes the place of what was typed. Only typing opens the list: moving
  // the caret, pasting and undoing do not. The weight of the item at the caret goes up and down
  // by keys while no list is open. Ctrl+Enter (drawing) closes the list and passes through.
  import { tick, type Snippet } from "svelte";

  import { completions, type Completion } from "./api";
  import { caretPoint } from "./caret";
  import { loras } from "./loras.svelte";
  import { portal } from "./portal";
  import { pageWriting, write } from "./editing";
  import { fields, type FieldId } from "./fields.svelte";
  import { completing, suppresses, typing, type ListState } from "./keys";
  import { onMac } from "./platform";
  import {
    confirmed,
    fragment,
    placed,
    reweighed,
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
    aside,
    model,
    note,
    quiet = false,
  }: {
    id: string;
    label: string;
    /** Whether the label is read out but not shown: what the field lies under names it. */
    quiet?: boolean;
    /** The model whose LoRAs the candidates offer too. */
    model?: string | null;
    /** What stands beside the label of a prompt of the form, given which it is. */
    aside?: Snippet<[FieldId]>;
    /** What is told under the field without marking it wrong. */
    note?: string;
    value?: string;
    rows?: number;
    error?: string;
    element?: HTMLTextAreaElement | null;
  } = $props();

  const mac = onMac();
  const listId = $derived(`${id}-candidates`);

  let found = $state<Completion[]>([]);
  /** The candidate chosen, -1 for none. */
  let at = $state(-1);
  let open = $state(false);
  let place = $state<{ left: number; top: number; height: number } | null>(
    null,
  );
  let list = $state<HTMLElement | undefined>();
  const listState: ListState = $derived(
    !open ? "closed" : at < 0 ? "open" : "chosen",
  );
  /** The item the candidates are of. */
  let typed: Fragment | null = null;
  /** Counts the lookups: an answer to an older one is let go. */
  let asked = 0;
  let asking: AbortController | null = null;

  /** Which prompt of the form this is, if it is one. */
  const prompt: FieldId | null = $derived(
    id === "positive" || id === "negative" ? id : null,
  );

  // what it holds, for what reads the prompt of the form shown
  $effect(() => {
    if (prompt !== null) {
      fields.values[prompt] = value;
    }
  });

  // known as a prompt field of the page while it is there
  $effect(() => {
    const which = prompt;
    if (which === null) {
      return;
    }
    const held = element;
    fields.register(which, held);
    return () => fields.release(which, held);
  });

  function close() {
    asking?.abort();
    asked += 1;
    open = false;
    found = [];
    at = -1;
    place = null;
  }

  /** Looks up the item at the caret, unless nothing is typed of one. */
  function lookup() {
    if (element === null || element.selectionStart !== element.selectionEnd) {
      close();
      return;
    }
    // the field's own: the binding may take the input after this
    const item = fragment(element.value, element.selectionStart);
    if (item === null) {
      close();
      return;
    }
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
      answer = await completions(item.query, mine.signal, model);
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
    at = -1;
    place = null;
    open = true;
    await tick();
    position();
  }

  /** Puts the list under the line of the caret (over it when there is more room there), from
   * the item's left on that line, within the window. */
  function position() {
    if (!open || element === null || typed === null || list === undefined) {
      return;
    }
    const caret = caretPoint(element, element.selectionStart);
    const item = caretPoint(element, typed.start);
    const x = Math.abs(item.y - caret.y) < 1 ? item.x : caret.start;
    const borders = list.offsetHeight - list.clientHeight;
    const most = Math.min(320, window.innerHeight / 2);
    place = placed(
      { x, y: caret.y, line: caret.line },
      {
        width: list.offsetWidth,
        height: Math.min(list.scrollHeight + borders, most),
      },
      { width: window.innerWidth, height: window.innerHeight },
    );
  }

  function choose(candidate: Completion) {
    if (typed === null || element === null) {
      return;
    }
    const edit = confirmed(element.value, typed, candidate.insert);
    close();
    write(element, edit);
  }

  function oninput(event: Event) {
    if (pageWriting() || element === null) {
      return;
    }
    const kind = (event as InputEvent).inputType ?? "";
    if (kind.startsWith("history")) {
      // what an undo brings back is not left chosen, to be typed over
      const end = element.selectionEnd;
      element.setSelectionRange(end, end);
    }
    if (typing(kind)) {
      lookup();
    } else {
      close();
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.keyCode === 229) {
      return;
    }
    const act = completing(event, listState, mac);
    if (act === null) {
      // with no list to move in, Ctrl+K is still not the browser's (its search bar)
      if (suppresses(event)) {
        event.preventDefault();
      }
      return;
    }
    if (act === "pass") {
      close();
      return;
    }
    event.preventDefault();
    switch (act) {
      case "next":
      case "previous":
        // no going round: above the first is nothing chosen
        at =
          act === "next"
            ? Math.min(at + 1, found.length - 1)
            : Math.max(at - 1, -1);
        if (at >= 0) {
          document
            .getElementById(`${id}-option-${at}`)
            ?.scrollIntoView?.({ block: "nearest" });
        }
        return;
      case "choose":
        choose(found[Math.max(at, 0)]);
        return;
      case "close":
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
          (name) => loras.strengthOf(name),
        );
        if (edit !== null) {
          write(element, edit);
        }
        return;
      }
    }
  }

  /** What a candidate tells under its name. */
  function describe(candidate: Completion): string {
    switch (candidate.kind) {
      case "tag":
        return candidate.ja ?? "";
      case "lora":
        return candidate.title;
      default:
        return candidate.insert;
    }
  }

  /** The mark of a candidate that is no tag. */
  const MARKS: Record<string, string> = {
    set: "[SET]",
    lora: "[LoRA]",
    character: "[キャラ]",
  };

  function keyOf(candidate: Completion): string {
    return `${candidate.kind}:${candidate.kind === "tag" ? candidate.name : candidate.id}`;
  }
</script>

<svelte:window onscroll={position} onresize={position} />

<div class="field">
  <div class="label-row">
    <label class="label" class:quiet for={id}>{label}</label>
    {#if aside !== undefined && prompt !== null}{@render aside(prompt)}{/if}
  </div>
  <textarea
    {id}
    {rows}
    bind:value
    bind:this={element}
    spellcheck="false"
    role="combobox"
    aria-autocomplete="list"
    aria-expanded={open}
    aria-controls={open ? listId : undefined}
    aria-activedescendant={open && at >= 0 ? `${id}-option-${at}` : undefined}
    aria-invalid={error === undefined ? undefined : "true"}
    aria-describedby={error === undefined ? undefined : `${id}-error`}
    {oninput}
    onfocus={() => {
      if (prompt !== null) {
        fields.last = prompt;
      }
    }}
    onclick={close}
    {onkeydown}
    onscroll={position}
    onblur={close}></textarea>
  {#if open}
    <ul
      class="candidates"
      id={listId}
      role="listbox"
      aria-label="{label}の候補"
      use:portal
      bind:this={list}
      style:left={place === null ? undefined : `${place.left}px`}
      style:top={place === null ? undefined : `${place.top}px`}
      style:max-height={place === null ? undefined : `${place.height}px`}
      style:visibility={place === null ? "hidden" : undefined}
    >
      {#each found as candidate, index (keyOf(candidate))}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="{id}-option-{index}"
          role="option"
          aria-selected={index === at}
          data-kind={candidate.kind}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => choose(candidate)}
        >
          <span class="line">
            {#if candidate.kind === "tag"}
              <span class="name">{candidate.insert}</span>
              {#if candidate.matched === "alias"}
                <span class="alias">別名で一致</span>
              {/if}
              <span class="about">
                <span class="slot">{slotName(candidate.slot)}</span>
                <span class="posts">{postCount(candidate.posts)}</span>
              </span>
            {:else}
              <span class="mark">{MARKS[candidate.kind]}</span>
              <span class="name"
                >{candidate.kind === "set"
                  ? candidate.label
                  : candidate.name}</span
              >
              {#if candidate.kind === "lora"}
                <span class="about">
                  <span class="posts">強度 {candidate.strength}</span>
                </span>
              {/if}
            {/if}
          </span>
          {#if describe(candidate) !== ""}
            <span class={candidate.kind === "tag" ? "ja" : "ja body"}
              >{describe(candidate)}</span
            >
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if error !== undefined}
    <p class="error" id="{id}-error">{error}</p>
  {/if}
  {#if note !== undefined}
    <p class="error" role="alert">{note}</p>
  {/if}
</div>

<style lang="sass">
  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    min-width: 0

  // wrap tools cleanly onto a second row when the panel or viewport is narrow
  .label-row
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-1) var(--sp-2)
    min-height: 26px
    min-width: 0

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  .quiet
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap

  // what stands beside a label that is not shown keeps its place at the row's end
  .label-row:has(.quiet)
    justify-content: flex-end

  textarea
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit
    line-height: 1.5
    resize: vertical

    &:focus-visible
      border-color: var(--c-accent)

    &[aria-invalid="true"]
      border-color: var(--c-danger)

  // the candidates by the caret, within the window (DESIGN.md, 候補の一覧)
  .candidates
    position: fixed
    // over a dialog, for the prompt of a set
    z-index: 25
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

  // each candidate whole: names wrap rather than be cut (DESIGN.md, 候補の一覧)
  li
    display: flex
    flex-direction: column
    justify-content: center
    gap: 2px
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    cursor: pointer

    &[aria-selected="true"]
      background: var(--c-hover-1)
      box-shadow: inset 2px 0 0 var(--c-accent)

      // the muted text over the row chosen falls short of 4.5:1 in the dark
      .ja, .about, .alias
        color: var(--c-on-surface)

  .line
    display: flex
    align-items: baseline
    gap: var(--sp-2)

  .mark
    flex-shrink: 0
    color: var(--c-accent-text)
    font-size: var(--fs-xs)
    font-weight: 600

  .name
    min-width: 0
    overflow-wrap: anywhere
    font-size: var(--fs-md)

  .alias
    flex-shrink: 0
    padding: 0 var(--sp-1)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .about
    display: flex
    flex-shrink: 0
    gap: var(--sp-2)
    margin-left: auto
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .ja
    overflow-wrap: anywhere
    color: var(--c-muted)
    font-size: var(--fs-sm)

  // the beginning of a set's prompt
  .body
    display: -webkit-box
    overflow: hidden
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
