<script lang="ts">
  import { tick, untrack } from "svelte";

  import { Refused, fetchFinal, finalPicture, type Final } from "./api";
  import { bundling } from "./bundling.svelte";
  import { edit } from "./edit.svelte";
  import ActionMenu from "./ActionMenu.svelte";
  import type { Choice } from "./actionMenu";
  import {
    INPAINT_UNAVAILABLE,
    applyChoice,
    bundleChoice,
    extractPoseChoice,
    img2imgChoice,
    inpaintChoice,
    labelChoice,
    relayChoice,
    toolChoices,
    turnaroundChoice,
  } from "./imageActions";
  import { toolUnavailableReason } from "./tools";
  import { models } from "./models.svelte";
  import { working } from "./working.svelte";
  import { applying } from "./applying.svelte";
  import { album } from "./album.svelte";
  import { labeling } from "./labeling.svelte";
  import { feed } from "./feed.svelte";
  import { selection } from "./selection.svelte";
  import Icon from "./Icon.svelte";
  import { action, editable } from "./keys";
  import Modal from "./Modal.svelte";
  import { portal } from "./portal";
  import Recipe from "./RecipeList.svelte";
  import { kindOf, markOf, sizeOf } from "./shelf";
  import { finalLayout } from "./viewer";
  import { finalStateName, stateName } from "./words";

  let {
    id,
    onmove,
    onclose,
    onrelay,
    oninpaint,
    onimg2img,
    onbundle,
    onextractpose,
    onturnaround,
    list,
    total,
  }: {
    id: number;
    /** Shows another finished picture of the list. */
    onmove: (id: number) => void;
    onclose: () => void;
    /** Hands the picture on to an edit, as one of its pictures. */
    onrelay?: (id: number) => void;
    /** Opens the picture to draw a part of it again. */
    oninpaint?: (final: Final) => void;
    /** Opens the picture to generate a full-frame SDXL img2img variation. */
    onimg2img?: (final: Final) => void;
    /** Adds the picture to a character. */
    onbundle?: (id: number) => void;
    /** Starts SAM 3D Body pose extraction from this picture. */
    onextractpose?: (id: number) => void;
    /** Starts 360-degree turnaround generation from this picture. */
    onturnaround?: (id: number) => void;
    /** The pictures it goes through, when not the shelf's, and how many there are of them. */
    list?: Final[];
    total?: number;
  } = $props();

  // one older than the finished pictures listed is read by itself, again on each change
  let alone = $state<Final | null>(null);
  /** ID of a picture whose deletion request is currently in flight. */
  let deletingId = $state<number | null>(null);
  const removing = $derived(deletingId === id);
  /** The pictures the viewer goes through: those it was opened among (the album's, narrowed),
   * else the shelf's. */
  const sequence = $derived(list ?? feed.finals);
  const index = $derived(sequence.findIndex((final) => final.id === id));
  const listed = $derived(index >= 0 ? sequence[index] : null);
  const final = $derived(listed ?? (alone?.id === id ? alone : null));

  let mounted = true;
  $effect(() => () => {
    mounted = false;
  });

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
    const target = id;
    if (listed !== null || deletingId === target) {
      return;
    }
    const controller = new AbortController();
    let stale = false;
    fetchFinal(target, controller.signal)
      .then((read) => {
        if (!stale && id === target) {
          alone = read;
        }
      })
      .catch((error: unknown) => {
        if (
          stale ||
          controller.signal.aborted ||
          deletingId === target ||
          id !== target
        ) {
          return;
        }
        // one deleted meanwhile is gone; any other failure is read again on the next change
        if (error instanceof Refused && error.status === 404) {
          onclose();
        }
      });
    return () => {
      stale = true;
      controller.abort();
    };
  });

  let innerWidth = $state(window.innerWidth);
  /** How high the controls are laid out: more rows of them leave the picture less room. */
  let controlsHigh = $state(0);
  let controls = $state<HTMLElement | null | undefined>();

  // followed as they are laid out again (a browser without the observer keeps two rows)
  $effect(() => {
    const watching = controls;
    if (watching == null || typeof ResizeObserver === "undefined") {
      controlsHigh = 0;
      return;
    }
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
  /** Whether the picture is shown in distraction-free full-viewport viewing mode. */
  let fullscreen = $state(false);
  let fullscreenDialog = $state<HTMLElement | null | undefined>();
  let fullscreenExit = $state<HTMLButtonElement | null | undefined>();
  let failed = $state<string | null>(null);
  let holder = $state<HTMLElement | null | undefined>();

  const title = $derived(
    final === null
      ? ""
      : index >= 0
        ? `${markOf(final, models.list)} ${index + 1}/${total ?? sequence.length}`
        : markOf(final, models.list),
  );
  const statusText = $derived(
    final === null
      ? ""
      : kindOf(final) === "gacha"
        ? finalStateName(final.state)
        : `${markOf(final, models.list)} ${stateName(final.state)}`,
  );
  const pictureSize = $derived(final === null ? null : sizeOf(final));
  const pictureSrc = $derived(
    final === null
      ? ""
      : finalPicture(original && source !== null ? source : final.id),
  );
  const pictureAlt = $derived(
    final === null
      ? ""
      : original && source !== null
        ? final.recipe?.masked === false
          ? "元の絵"
          : "描き直す前の絵"
        : `${markOf(final, models.list)} seed ${final.seed}`,
  );

  // Move fullscreen overlay to document.body after Modal so it stacks on top and stays topmost.
  $effect(() => {
    if (!fullscreen || fullscreenDialog == null) {
      return;
    }
    const mountedOverlay = portal(fullscreenDialog);
    (fullscreenExit ?? fullscreenDialog).focus();
    return () => {
      mountedOverlay.destroy();
    };
  });

  // another picture is shown fitted, and clears per-picture state
  $effect(() => {
    void id;
    alone = null;
    whole = false;
    original = false;
    failed = null;
    // what was told of another picture goes with it
    untrack(() => {
      if (bundling.told?.from === "viewer") {
        bundling.told = null;
      }
      if (working.told?.from === "viewer") {
        working.told = null;
      }
      if (applying.told?.from === "viewer") {
        applying.told = null;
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
      active.isConnected &&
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

  /** What is done with the picture elsewhere: handed on to an edit, drawn again in part,
   * twice as large or cut out by a tool, or added to a character. A tool that cannot be run
   * stays, with why. */
  const choices = $derived.by((): Choice[] => {
    if (final === null || final.state !== "done") {
      return [];
    }
    const shown = final;
    return [
      ...(onrelay === undefined
        ? []
        : [relayChoice(() => onrelay?.(shown.id))]),
      ...(oninpaint === undefined
        ? []
        : [
            inpaintChoice(
              () => oninpaint?.(shown),
              models.inpaint ? null : INPAINT_UNAVAILABLE,
            ),
          ]),
      ...(onimg2img === undefined
        ? []
        : [
            img2imgChoice(
              () => onimg2img?.(shown),
              models.list.some((one) => one.family === "sdxl" && one.available)
                ? null
                : "使えるSDXLモデルがありません",
            ),
          ]),
      ...toolChoices(
        models.tools,
        working.sending,
        (does) => void working.ask(does, [shown.id], "viewer"),
      ),
      ...(models.tools.length > 0 && onextractpose !== undefined
        ? [
            extractPoseChoice(
              () => onextractpose?.(shown.id),
              toolUnavailableReason(models.tools, "sam-3d-body"),
            ),
          ]
        : []),
      ...(models.tools.length > 0 && onturnaround !== undefined
        ? [
            turnaroundChoice(
              () => onturnaround?.(shown.id),
              toolUnavailableReason(models.tools, "minimini-h3-turnaround"),
            ),
          ]
        : []),
      applyChoice(() => applying.open([shown.id], "viewer")),
      { ...labelChoice(() => labeling.open([shown.id])), apart: true },
      ...(onbundle === undefined
        ? []
        : [bundleChoice(() => onbundle?.(shown.id))]),
    ];
  });

  const PREVIOUS = 'button[aria-label="前の絵"]';
  const NEXT = 'button[aria-label="次の絵"]';
  const FULLSCREEN = "button[data-fullscreen-enter]";
  const WHOLE = 'button[aria-label="原寸"]';
  const DELETE = "button[data-delete]";

  function neighbour(step: -1 | 1): number | null {
    return index < 0 ? null : (sequence[index + step]?.id ?? null);
  }

  function move(step: -1 | 1) {
    const next = neighbour(step);
    if (next !== null) {
      onmove(next);
      if (!fullscreen) {
        void (step < 0 ? focusOn(PREVIOUS, NEXT) : focusOn(NEXT, PREVIOUS));
      }
    }
  }

  function enterFullscreen() {
    if (final?.state !== "done") {
      return;
    }
    fullscreen = true;
  }

  async function exitFullscreen() {
    if (!fullscreen) {
      return;
    }
    fullscreen = false;
    await focusOn(FULLSCREEN, WHOLE, NEXT, PREVIOUS, DELETE);
  }

  async function act(what: () => Promise<void>) {
    failed = null;
    try {
      await what();
    } catch (error) {
      failed = `できませんでした: ${error instanceof Error ? error.message : String(error)}`;
    }
  }

  /** Cancels the picture still to be drawn; the keys go on to the pictures beside it, not to
   * deleting it. */
  async function cancel(final: Final) {
    await act(() => feed.cancelFinal(final.id));
    await focusOn(NEXT, PREVIOUS);
  }

  /** Deletes the picture immediately; protected pictures return 409 with why. */
  async function remove() {
    const gone = id;
    if (deletingId === gone) {
      return;
    }
    deletingId = gone;
    failed = null;
    try {
      await feed.removeFinal(gone);
      // a picture gone from the shelf is no picture of the edit or selection either
      edit.forget(gone);
      selection.forget(gone);
      if (mounted && id === gone) {
        onclose();
      }
    } catch (error) {
      if (mounted && id === gone) {
        // what keeps it (the album, characters, templates, what is still being made) and how to
        // let it go, as the desk tells it
        failed = `${error instanceof Refused && error.status === 409 ? "消せません" : "できませんでした"}: ${error instanceof Error ? error.message : String(error)}`;
        deletingId = null;
        await focusOn(DELETE);
        return;
      }
    } finally {
      if (deletingId === gone) {
        deletingId = null;
      }
    }
  }

  function onkeydown(event: KeyboardEvent) {
    const open = document.querySelectorAll('[aria-modal="true"]');
    const top = open[open.length - 1];
    if (
      event.defaultPrevented ||
      top === undefined ||
      editable(event.target as Element | null)
    ) {
      return;
    }
    if (fullscreen && fullscreenDialog != null && top === fullscreenDialog) {
      if (event.key === "Escape") {
        event.preventDefault();
        void exitFullscreen();
        return;
      }
      if (event.key === "Tab") {
        event.preventDefault();
        (fullscreenExit ?? fullscreenDialog).focus();
        return;
      }
      const act = action(event, "viewer");
      if (act === "previous" || act === "next") {
        event.preventDefault();
        move(act === "previous" ? -1 : 1);
      }
      return;
    }
    if (holder == null || !top.contains(holder)) {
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
    } else if (act === "album" && final?.state === "done") {
      event.preventDefault();
      void album.toggle(final.id, final.album === true);
    } else if (act === "label" && final?.state === "done") {
      event.preventDefault();
      labeling.open([final.id]);
    }
  }
</script>

<svelte:window {onkeydown} bind:innerWidth bind:innerHeight />

{#if final !== null && layout !== null}
  <Modal {title} size={layout.beside ? "fit" : "full"} {onclose}>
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
              <!-- how it is looked at and kept, quiet; then what is done with it -->
              <button
                class="icon-btn"
                type="button"
                aria-label="原寸"
                title={whole ? "窓に収める" : "原寸で見る"}
                aria-pressed={whole}
                data-autofocus
                onclick={() => (whole = !whole)}
              >
                <Icon name={whole ? "zoom-out" : "zoom-in"} />
              </button>
              <button
                class="icon-btn"
                type="button"
                data-fullscreen-enter
                aria-label="全画面表示"
                title="全画面で見る"
                aria-pressed={fullscreen}
                onclick={enterFullscreen}
              >
                <Icon name="maximize" />
              </button>
              <button
                class="icon-btn"
                type="button"
                data-album
                aria-pressed={final.album === true}
                aria-label={final.album === true
                  ? "アルバムから外す"
                  : "アルバムに入れる"}
                title={final.album === true
                  ? "アルバムから外す（s）"
                  : "アルバムに入れる（s）"}
                onclick={() =>
                  void album.toggle(final.id, final.album === true)}
              >
                <Icon name={final.album === true ? "star-filled" : "star"} />
              </button>
              <a
                class="btn compact"
                href={finalPicture(final.id)}
                download="image-desk-{final.id}.png"
              >
                <Icon name="download" />保存
              </a>
              {#if choices.length > 0}
                <ActionMenu label="使う" id="use-choices" {choices} />
              {/if}
              {#if source !== null}
                <button
                  class="btn compact"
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
                class="btn danger compact"
                type="button"
                onclick={() => void cancel(final)}
              >
                取り消す
              </button>
            {/if}
            <button
              class="icon-btn danger"
              type="button"
              data-delete
              aria-label="削除"
              title="削除"
              disabled={removing}
              aria-busy={removing}
              onclick={() => void remove()}
            >
              <Icon name="trash" />
            </button>
          </div>
        </div>
        {#if final.state === "done"}
          <!-- its labels: each taken off here, more put on by the button at their end, which
               stays where there is none -->
          <ul class="tags labels" aria-label="この絵のラベル">
            {#each final.labels ?? [] as label (label.id)}
              <li>
                <span>{label.name}</span>
                <button
                  class="icon-btn"
                  type="button"
                  aria-label="「{label.name}」をはがす"
                  title="はがす"
                  onclick={() => void album.unlabel([final.id], label.id)}
                >
                  <Icon name="x" />
                </button>
              </li>
            {/each}
            <li class="more-labels">
              <button
                class="add-label"
                type="button"
                aria-label="ラベルを貼る"
                title="ラベルを貼る（Shift+L）"
                onclick={() => labeling.open([final.id])}
              >
                <Icon name="plus" />ラベル
              </button>
            </li>
          </ul>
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
        {#if applying.told?.from === "viewer"}
          <p
            class="state-line told"
            class:error={applying.told.failed}
            role={applying.told.failed ? "alert" : "status"}
          >
            {applying.told.text}
          </p>
        {/if}
        {#if working.told?.from === "viewer"}
          <p
            class="state-line told"
            class:error={working.told.failed}
            role={working.told.failed ? "alert" : "status"}
          >
            {working.told.text}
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
            class="checker"
            src={pictureSrc}
            alt={pictureAlt}
            width={pictureSize?.width}
            height={pictureSize?.height}
          />
        </div>
      {:else}
        <p class="frame state-line" class:error={final.state === "failed"}>
          {#if final.state === "running"}
            <span class="spinner" aria-hidden="true"></span>
          {/if}
          {statusText}{#if final.error !== null}: {final.error}{/if}
        </p>
      {/if}
      <div class="recipe">
        <Recipe
          recipe={final.recipe}
          seed={final.seed}
          {final}
          onopen={(source) => {
            // the keys stay in the viewer, on going through the pictures
            onmove(source);
            void focusOn(NEXT, PREVIOUS);
          }}
        />
      </div>
    </div>
  </Modal>
  {#if fullscreen}
    <div
      class="fullscreen-viewer"
      data-fullscreen-viewer
      data-state={final.state}
      role="dialog"
      aria-modal="true"
      aria-label="{title} 全画面表示"
      tabindex="-1"
      bind:this={fullscreenDialog}
    >
      <button
        class="fullscreen-exit"
        type="button"
        data-fullscreen-exit
        aria-label="全画面を閉じる"
        title="全画面を閉じる（Esc）"
        bind:this={fullscreenExit}
        onclick={() => void exitFullscreen()}
      >
        <Icon name="minimize" />
      </button>
      {#if final.state === "done" && pictureSize !== null}
        <img
          class="fullscreen-image checker"
          src={pictureSrc}
          alt={pictureAlt}
          width={pictureSize.width}
          height={pictureSize.height}
          style:--ratio={pictureSize.width / Math.max(pictureSize.height, 1)}
        />
      {:else}
        <p
          class="fullscreen-state state-line"
          class:error={final.state === "failed"}
        >
          {#if final.state === "running"}
            <span class="spinner" aria-hidden="true"></span>
          {/if}
          {statusText}{#if final.error !== null}: {final.error}{/if}
        </p>
      {/if}
    </div>
  {/if}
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
  .actions, .group
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .group:first-child
    margin-right: var(--sp-2)

  .group:not(:first-child)
    display: contents

  // the buttons in words as high as the signs beside them, for the row to be one line
  .actions :global(.btn)
    min-height: 36px

  // the labels it bears; what puts another on stands at their end
  .labels
    .more-labels
      padding: 0
      border-style: dashed

    // what puts a label on, named so in words beside its sign
    .add-label
      display: inline-flex
      align-items: center
      gap: 2px
      height: 28px
      padding: 0 var(--sp-2) 0 var(--sp-1)
      border: none
      border-radius: var(--radius-sm)
      background: transparent
      color: var(--c-on-surface)
      font: inherit
      cursor: pointer

      &:hover
        background: var(--c-hover-1)

      :global(.icon)
        width: 16px
        height: 16px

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

  // full-viewport viewing overlay: picture centered and maximized, single quiet corner exit
  .fullscreen-viewer
    position: fixed
    inset: 0
    z-index: 20
    display: flex
    align-items: center
    justify-content: center
    width: 100vw
    height: 100dvh
    overflow: hidden
    background: var(--c-surface)

    &:focus-visible
      outline: none

  .fullscreen-image
    display: block
    width: min(100vw, calc(100dvh * var(--ratio)))
    height: min(100dvh, calc(100vw / var(--ratio)))
    max-width: 100vw
    max-height: 100dvh
    object-fit: contain

  .fullscreen-state
    max-width: min(480px, calc(100vw - 2 * var(--sp-4)))
    text-align: center

  .fullscreen-exit
    position: fixed
    top: var(--sp-3)
    right: var(--sp-3)
    z-index: 1
    display: inline-flex
    align-items: center
    justify-content: center
    width: 36px
    height: 36px
    padding: 0
    border: 1px solid color-mix(in srgb, var(--c-border-strong) 70%, transparent)
    border-radius: var(--radius-sm)
    background: color-mix(in srgb, var(--c-surface-raised) 55%, transparent)
    color: var(--c-on-surface)
    opacity: 0.45
    cursor: pointer
    transition: opacity 150ms, background 150ms, border-color 150ms

    &:hover, &:focus-visible
      opacity: 1
      border-color: var(--c-border-strong)
      background: var(--c-surface-raised)
</style>
