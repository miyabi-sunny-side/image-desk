<script lang="ts">
  import { tick, untrack } from "svelte";

  import {
    Refused,
    fetchCharacters,
    fetchFinal,
    finalPicture,
    type Final,
  } from "./api";
  import { bundling } from "./bundling.svelte";
  import { heldBy, holders } from "./characters";
  import { edit } from "./edit.svelte";
  import { sending } from "./sending.svelte";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import { action, editable } from "./keys";
  import Modal from "./Modal.svelte";
  import Recipe from "./RecipeList.svelte";
  import { kindOf, KIND_NAMES, sizeOf } from "./shelf";
  import { finalLayout } from "./viewer";
  import { stateName } from "./words";

  let {
    id,
    onmove,
    onclose,
    onrelay,
    oninpaint,
    onbundle,
  }: {
    id: number;
    /** Shows another finished picture of the list. */
    onmove: (id: number) => void;
    onclose: () => void;
    /** Hands the picture on to an edit, as one of its pictures. */
    onrelay?: (id: number) => void;
    /** Opens the picture to draw a part of it again. */
    oninpaint?: (final: Final) => void;
    /** Adds the picture to a character. */
    onbundle?: (id: number) => void;
  } = $props();

  // one older than the finished pictures listed is read by itself, again on each change
  let alone = $state<Final | null>(null);
  const index = $derived(feed.finals.findIndex((final) => final.id === id));
  const listed = $derived(index >= 0 ? feed.finals[index] : null);
  const final = $derived(listed ?? alone);

  /** Whether the picture an inpaint drew again is shown in the result's place. */
  let original = $state(false);
  /** The picture an inpaint was drawn from, to look at in the result's place. */
  const source = $derived(
    final?.recipe?.strength !== undefined
      ? (final.recipe.inputs?.[0] ?? null)
      : null,
  );

  $effect(() => {
    void feed.reads;
    if (listed !== null) {
      return;
    }
    fetchFinal(id)
      .then((read) => (alone = read))
      .catch((error: unknown) => {
        // one deleted meanwhile is gone; any other failure is read again on the next change
        if (error instanceof Refused && error.status === 404) {
          onclose();
        }
      });
  });

  let innerWidth = $state(window.innerWidth);
  /** How high the controls are laid out: more rows of them leave the picture less room. */
  let controlsHigh = $state(0);
  let controls = $state<HTMLElement | undefined>();

  // followed as they are laid out again (a browser without the observer keeps two rows)
  $effect(() => {
    if (controls === undefined || typeof ResizeObserver === "undefined") {
      return;
    }
    const watching = controls;
    const watch = new ResizeObserver(() => {
      controlsHigh = watching.offsetHeight;
    });
    watch.observe(watching);
    return () => watch.disconnect();
  });
  let innerHeight = $state(window.innerHeight);
  const layout = $derived(
    final === null
      ? null
      : finalLayout(
          innerWidth,
          innerHeight,
          sizeOf(final).width,
          sizeOf(final).height,
          // as they are laid out above it, with the gap below them
          controlsHigh > 0 ? controlsHigh + 12 : undefined,
        ),
  );

  /** Whether the picture is shown at its own size, to be looked over part by part. */
  let whole = $state(false);
  let confirming = $state(false);
  let failed = $state<string | null>(null);
  let holder = $state<HTMLElement | undefined>();

  // another picture is shown fitted, and asks anew
  $effect(() => {
    void id;
    whole = false;
    original = false;
    confirming = false;
    failed = null;
    handOpen = false;
    // what was told of another picture goes with it
    untrack(() => {
      if (bundling.told?.from === "viewer") {
        bundling.told = null;
      }
    });
  });

  /** Puts the keys on the first of the controls `selectors` name that can be pressed. */
  async function focusOn(...selectors: string[]) {
    await tick();
    // unless the keys went out of the viewer meanwhile, to a dialog over it
    const active = document.activeElement;
    if (
      active !== null &&
      active !== document.body &&
      holder?.closest("[role=dialog]")?.contains(active) !== true
    ) {
      return;
    }
    for (const selector of selectors) {
      const control = holder?.querySelector<HTMLButtonElement>(selector);
      if (control !== null && control !== undefined && !control.disabled) {
        control.focus();
        return;
      }
    }
  }

  /** Where the picture is handed on to: the edit, drawing a part again, a character, and
   * video-desk while it is set. */
  const handings = $derived(
    final === null || final.state !== "done"
      ? []
      : [
          ...(onrelay === undefined
            ? []
            : [
                {
                  label: "加工へ渡す",
                  mark: "data-relay",
                  run: () => onrelay?.(final.id),
                },
              ]),
          ...(oninpaint === undefined
            ? []
            : [
                {
                  label: "一部を描き直す",
                  mark: "data-inpaint",
                  run: () => oninpaint?.(final),
                },
              ]),
          ...(onbundle === undefined
            ? []
            : [
                {
                  label: "キャラクターへ足す",
                  mark: "data-bundle",
                  run: () => onbundle?.(final.id),
                },
              ]),
          ...(sending.on
            ? [
                {
                  label: "video-desk へ送る",
                  mark: "data-send",
                  run: () => sending.open({ pictures: [final.id] }),
                },
              ]
            : []),
        ],
  );
  let handOpen = $state(false);
  let handButton = $state<HTMLButtonElement | undefined>();

  /** Opens the choices, the keys on the one at `at` (-1 the last). */
  async function openHand(at: number) {
    handOpen = true;
    await tick();
    const choices = [
      ...(holder?.querySelectorAll<HTMLElement>("#hand-choices button") ?? []),
    ];
    choices.at(at)?.focus();
  }

  /** Closes the choices; the keys go back to their button. */
  function closeHand() {
    handOpen = false;
    handButton?.focus();
  }

  /** A choice is done from the button of the choices, so that a dialog it opens gives the
   * keys back there. */
  function choose(run: () => void) {
    closeHand();
    run();
  }

  /** The keys left the choices and their button: they close, and the keys stay where they
   * went. */
  function onhandout(event: FocusEvent) {
    const to = event.relatedTarget;
    if (
      handOpen &&
      !(to instanceof Node && (event.currentTarget as HTMLElement).contains(to))
    ) {
      handOpen = false;
    }
  }

  function onhandkey(event: KeyboardEvent) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      void openHand(event.key === "ArrowDown" ? 0 : -1);
    } else if (event.key === "Escape" && handOpen) {
      event.preventDefault();
      closeHand();
    }
  }

  /** ↑ ↓ (and j k) move among the choices, Home and End to their ends, Esc closes them. */
  function onchoicekey(event: KeyboardEvent) {
    const choices = [
      ...(holder?.querySelectorAll<HTMLElement>("#hand-choices button") ?? []),
    ];
    const at = choices.indexOf(document.activeElement as HTMLElement);
    const to =
      event.key === "ArrowDown" || event.key === "j"
        ? Math.min(at + 1, choices.length - 1)
        : event.key === "ArrowUp" || event.key === "k"
          ? Math.max(at - 1, 0)
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? choices.length - 1
              : null;
    if (to !== null) {
      event.preventDefault();
      choices[to]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      closeHand();
    } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      // the pictures before and after stay where they are while choosing
      event.preventDefault();
    }
  }

  const PREVIOUS = 'button[aria-label="前の絵"]';
  const NEXT = 'button[aria-label="次の絵"]';
  const DELETE = "button[data-delete]";

  function neighbour(step: -1 | 1): number | null {
    return index < 0 ? null : (feed.finals[index + step]?.id ?? null);
  }

  function move(step: -1 | 1) {
    const next = neighbour(step);
    if (next !== null) {
      onmove(next);
      void (step < 0 ? focusOn(PREVIOUS, NEXT) : focusOn(NEXT, PREVIOUS));
    }
  }

  async function act(what: () => Promise<void>) {
    failed = null;
    try {
      await what();
    } catch (error) {
      failed = `できませんでした: ${error instanceof Error ? error.message : String(error)}`;
    }
  }

  async function ask() {
    confirming = true;
    await tick();
    holder?.querySelector<HTMLButtonElement>("[data-keep]")?.focus();
  }

  /** Calls the deleting off; the keys go back to where it was asked for. */
  function keep() {
    confirming = false;
    void focusOn(DELETE);
  }

  async function cancel(final: Final) {
    await act(() => feed.cancelFinal(final.id));
    await focusOn(DELETE);
  }

  /** Deletes the picture; one a character holds is refused, and who holds it told. */
  async function remove() {
    failed = null;
    // read before the deleting: the viewer may close meanwhile, its picture gone
    const gone = id;
    try {
      await feed.removeFinal(gone);
      // a picture gone from the shelf is no picture of the edit either
      edit.forget(gone);
      onclose();
    } catch (error) {
      const names =
        error instanceof Refused && error.status === 409
          ? await fetchCharacters().then(
              (all) => holders(all, gone),
              () => [],
            )
          : [];
      failed =
        names.length > 0
          ? heldBy(names)
          : `できませんでした: ${error instanceof Error ? error.message : String(error)}`;
      confirming = false;
      await focusOn(DELETE);
    }
  }

  function onkeydown(event: KeyboardEvent) {
    const open = document.querySelectorAll('[aria-modal="true"]');
    const top = open[open.length - 1];
    if (
      event.defaultPrevented ||
      holder === undefined ||
      top === undefined ||
      !top.contains(holder) ||
      editable(event.target as Element | null)
    ) {
      return;
    }
    const act = action(event, "viewer");
    if (act === "previous" || act === "next") {
      event.preventDefault();
      move(act === "previous" ? -1 : 1);
    } else if (
      act === "relay" &&
      final?.state === "done" &&
      onrelay !== undefined
    ) {
      event.preventDefault();
      onrelay(final.id);
    }
  }
</script>

<svelte:window {onkeydown} bind:innerWidth bind:innerHeight />

{#if final !== null && layout !== null}
  <Modal
    title={index >= 0
      ? `${KIND_NAMES[kindOf(final)]} ${index + 1}/${feed.finals.length}`
      : KIND_NAMES[kindOf(final)]}
    size={layout.beside ? "fit" : "full"}
    {onclose}
  >
    <div
      class="final-viewer"
      class:beside={layout.beside}
      data-viewer="final"
      data-state={final.state}
      style:--high="{layout.high}px"
      bind:this={holder}
    >
      <div class="controls" bind:this={controls}>
        <div class="actions">
          <div class="group">
            <button
              class="icon-btn"
              type="button"
              aria-label="前の絵"
              disabled={neighbour(-1) === null}
              onclick={() => move(-1)}
            >
              <Icon name="chevron-left" />
            </button>
            <button
              class="icon-btn"
              type="button"
              aria-label="次の絵"
              disabled={neighbour(1) === null}
              onclick={() => move(1)}
            >
              <Icon name="chevron-right" />
            </button>
          </div>
          <div class="group">
            {#if final.state === "done"}
              <button
                class="btn"
                type="button"
                aria-pressed={whole}
                data-autofocus
                onclick={() => (whole = !whole)}
              >
                原寸
              </button>
              <a
                class="btn"
                href={finalPicture(final.id)}
                download="image-desk-{final.id}.png"
              >
                <Icon name="download" />保存
              </a>
              {#if handings.length > 0}
                <!-- what is done with the picture elsewhere: one button, its choices below it -->
                <div class="hand" onfocusout={onhandout}>
                  <button
                    class="btn"
                    type="button"
                    aria-haspopup="true"
                    aria-expanded={handOpen}
                    aria-controls="hand-choices"
                    data-hand
                    bind:this={handButton}
                    onclick={() => (handOpen ? closeHand() : void openHand(0))}
                    onkeydown={onhandkey}
                  >
                    渡す<Icon name="chevron-down" />
                  </button>
                  {#if handOpen}
                    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
                    <ul
                      class="choices"
                      id="hand-choices"
                      aria-label="渡す先"
                      onkeydown={onchoicekey}
                    >
                      {#each handings as handing (handing.mark)}
                        <li>
                          <button
                            type="button"
                            {...{ [handing.mark]: true }}
                            onclick={() => choose(handing.run)}
                          >
                            {handing.label}
                          </button>
                        </li>
                      {/each}
                    </ul>
                  {/if}
                </div>
              {/if}
              {#if source !== null}
                <button
                  class="btn"
                  type="button"
                  aria-pressed={original}
                  data-original
                  onclick={() => (original = !original)}
                >
                  元の絵
                </button>
              {/if}
            {/if}
            {#if final.state === "waiting" || final.state === "running"}
              <button
                class="btn"
                type="button"
                onclick={() => void cancel(final)}
              >
                取り消し
              </button>
            {/if}
            <button
              class="btn"
              type="button"
              data-delete
              disabled={confirming}
              onclick={() => void ask()}
            >
              <Icon name="trash" />削除
            </button>
          </div>
        </div>
        {#if confirming}
          <div class="confirm" role="group" aria-label="削除の確認">
            <p>
              {final.state === "done"
                ? "この絵の PNG を削除します。"
                : "この絵を一覧から削除します。"}
            </p>
            <button class="btn" type="button" data-keep onclick={keep}>
              キャンセル
            </button>
            <button
              class="btn danger"
              type="button"
              onclick={() => void remove()}
            >
              削除する
            </button>
          </div>
        {/if}
        {#if failed !== null}
          <p class="state-line error" role="alert">{failed}</p>
        {/if}
        {#if bundling.told?.from === "viewer"}
          <p
            class="state-line told"
            class:error={bundling.told.failed}
            role={bundling.told.failed ? "alert" : "status"}
          >
            {bundling.told.text}
          </p>
        {/if}
      </div>
      {#if final.state === "done"}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div
          class="frame"
          class:whole
          style:width={whole ? undefined : `${layout.width + 2}px`}
          tabindex={whole ? 0 : -1}
          aria-label={whole ? "原寸の絵" : undefined}
          role={whole ? "region" : undefined}
        >
          <img
            src={finalPicture(original && source !== null ? source : final.id)}
            alt={original && source !== null
              ? "描き直す前の絵"
              : `${KIND_NAMES[kindOf(final)]} seed ${final.seed}`}
            width={sizeOf(final).width}
            height={sizeOf(final).height}
          />
        </div>
      {:else}
        <p class="frame state-line" class:error={final.state === "failed"}>
          {#if final.state === "running"}
            <span class="spinner" aria-hidden="true"></span>
          {/if}
          {KIND_NAMES[kindOf(final)]}
          {stateName(final.state)}{#if final.error !== null}: {final.error}{/if}
        </p>
      {/if}
      <div class="recipe">
        <Recipe recipe={final.recipe} seed={final.seed} {final} />
      </div>
    </div>
  </Modal>
{/if}

<style lang="sass">
  // the controls above the picture, then what it was drawn from; or, where that shows it
  // larger, the picture beside them (viewer.ts)
  .final-viewer
    display: grid
    grid-template-columns: minmax(0, 1fr)
    grid-template-areas: "controls" "frame" "recipe"
    justify-items: start
    gap: var(--sp-3)

    &:not(.beside) .frame:not(.whole)
      justify-self: center

    &.beside
      grid-template-columns: minmax(0, auto) 300px
      grid-template-rows: auto 1fr
      grid-template-areas: "frame controls" "frame recipe"
      align-items: start
      column-gap: var(--sp-4)

  .controls
    grid-area: controls
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

  .recipe
    grid-area: recipe
    min-width: 0

  .frame
    grid-area: frame
    max-width: 100%
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    overflow: hidden

    img
      display: block
      width: 100%
      height: auto

    // at its own size, looked over within a frame as high as the window lets it be
    &.whole
      justify-self: stretch
      max-height: var(--high)
      overflow: auto

      img
        width: auto
        max-width: none

  // the ways before and after, then what is done with the picture, wrapping as one row: two
  // rows at the narrowest
  .actions, .group, .confirm
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .group:first-child
    margin-right: var(--sp-2)

  .group:not(:first-child)
    display: contents

  .hand
    position: relative

    .btn
      display: inline-flex
      align-items: center
      gap: var(--sp-1)

    :global(.icon)
      width: 16px
      height: 16px

  // the choices hang from their button, over the picture, as the menu does from its own
  .choices
    position: absolute
    top: calc(100% + 4px)
    left: 0
    z-index: 2
    min-width: 180px
    margin: 0
    padding: var(--sp-1) 0
    list-style: none
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)
    background: var(--c-surface-raised)
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)

    button
      display: block
      width: 100%
      padding: var(--sp-2) var(--sp-3)
      border: none
      background: transparent
      color: var(--c-on-surface)
      font: inherit
      text-align: left
      white-space: nowrap
      cursor: pointer

      &:hover
        background: var(--c-hover-1)

      // the ring of the keys within the list, not cut by its edge
      &:focus-visible
        outline-offset: -2px

  .confirm p
    flex-basis: 100%
    margin: 0
    font-size: var(--fs-sm)

  .btn[aria-pressed="true"]
    border-color: var(--c-accent)
    background: var(--c-accent-subtle)

  .btn:disabled, .icon-btn:disabled
    opacity: 0.5
    cursor: default

  a.btn, .btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    text-decoration: none

  .danger
    border-color: var(--c-danger)
    color: var(--c-danger)

  .state-line
    margin: 0
    padding: var(--sp-3)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

    &.error
      color: var(--c-danger)

    &.told:not(.error)
      padding: 0
      color: var(--c-on-surface)

    .spinner
      width: 0.9rem
      height: 0.9rem
</style>
