<script lang="ts">
  import { tick } from "svelte";

  import { candidatePicture, finalPicture } from "./api";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import { action, editable } from "./keys";
  import Modal from "./Modal.svelte";
  import Recipe from "./RecipeList.svelte";
  import { draftSize, stateName } from "./words";

  let {
    id,
    onmove,
    onclose,
    onfinal,
  }: {
    /** The candidate shown. */
    id: number;
    /** Shows another candidate of the gacha. */
    onmove: (id: number) => void;
    onclose: () => void;
    /** Opens the finished picture of `id`. */
    onfinal: (id: number) => void;
  } = $props();

  const found = $derived(feed.find(id));
  let failed = $state<string | null>(null);
  let holder = $state<HTMLElement | undefined>();

  // a candidate whose gacha was deleted meanwhile is gone
  $effect(() => {
    if (found === null) {
      onclose();
    }
  });

  $effect(() => {
    void id;
    failed = null;
  });

  function neighbour(step: -1 | 1): number | null {
    if (found === null) {
      return null;
    }
    return found.gacha.candidates[found.index + step]?.id ?? null;
  }

  /** Keeps the keys in the viewer when what held them went, or cannot be pressed. */
  async function settle() {
    await tick();
    const active = document.activeElement;
    if (
      active === null ||
      active === document.body ||
      !active.isConnected ||
      (active instanceof HTMLButtonElement && active.disabled)
    ) {
      holder?.closest<HTMLElement>("[role=dialog]")?.focus();
    }
  }

  function move(step: -1 | 1) {
    const next = neighbour(step);
    if (next !== null) {
      onmove(next);
      void settle();
    }
  }

  /** Asks for the finished picture, or opens it once it is drawn. */
  async function final() {
    const candidate = found?.gacha.candidates[found.index];
    if (candidate === undefined || candidate.state !== "done") {
      return;
    }
    const mark = candidate.final;
    if (mark?.state === "done") {
      onfinal(mark.id);
      return;
    }
    if (mark?.state === "waiting" || mark?.state === "running") {
      return;
    }
    failed = null;
    try {
      await feed.askFinal(candidate.id);
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
    await settle();
  }

  async function cancelFinal(final: number) {
    failed = null;
    try {
      await feed.cancelFinal(final);
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
    await settle();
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
    } else if (act === "final") {
      event.preventDefault();
      void final();
    }
  }
</script>

<svelte:window {onkeydown} />

{#if found !== null}
  {@const gacha = found.gacha}
  {@const candidate = gacha.candidates[found.index]}
  {@const [width, height] = draftSize(
    gacha.recipe.settings.width,
    gacha.recipe.settings.height,
  )}
  {@const mark = candidate.final}
  <Modal
    title="候補 {found.index + 1}/{gacha.candidates.length}"
    size="wide"
    {onclose}
  >
    <div class="viewer" data-viewer="candidate" bind:this={holder}>
      <div
        class="picture"
        data-state={candidate.state}
        style:aspect-ratio="{width} / {height}"
        style:width="{width}px"
      >
        {#if candidate.state === "done"}
          <img
            src={candidatePicture(candidate.id)}
            alt="候補 {found.index + 1} の下書き"
            {width}
            {height}
          />
        {:else}
          <p class="state-line" class:error={candidate.state === "failed"}>
            {#if candidate.state === "running"}
              <span class="spinner" aria-hidden="true"></span>
            {/if}
            {stateName(candidate.state)}{#if candidate.error !== null}: {candidate.error}{/if}
          </p>
        {/if}
      </div>
      <div class="side">
        <div class="nav">
          <button
            class="icon-btn"
            type="button"
            aria-label="前の候補"
            disabled={neighbour(-1) === null}
            onclick={() => move(-1)}
          >
            <Icon name="chevron-left" />
          </button>
          <button
            class="icon-btn"
            type="button"
            aria-label="次の候補"
            disabled={neighbour(1) === null}
            onclick={() => move(1)}
          >
            <Icon name="chevron-right" />
          </button>
        </div>
        {#if candidate.state === "done"}
          <div class="final" data-final={mark?.state ?? "none"}>
            {#if mark?.state === "done"}
              <button
                class="btn"
                type="button"
                data-autofocus
                onclick={() => onfinal(mark.id)}
              >
                本番を開く
              </button>
              <a
                class="btn"
                href={finalPicture(mark.id)}
                download="image-desk-{mark.id}.png"
              >
                <Icon name="download" />保存
              </a>
            {:else if mark?.state === "waiting" || mark?.state === "running"}
              <p class="state-line">
                {#if mark.state === "running"}
                  <span class="spinner" aria-hidden="true"></span>
                {/if}本番 {stateName(mark.state)}
              </p>
              <button
                class="btn"
                type="button"
                onclick={() => void cancelFinal(mark.id)}
              >
                本番を取り消し
              </button>
            {:else}
              {#if mark?.state === "failed"}
                <p class="state-line error">本番 失敗</p>
              {/if}
              <button
                class="btn"
                type="button"
                data-autofocus
                onclick={() => void final()}
              >
                本番出力
              </button>
            {/if}
          </div>
        {/if}
        {#if failed !== null}
          <p class="state-line error" role="alert">
            できませんでした: {failed}
          </p>
        {/if}
        <Recipe recipe={gacha.recipe} seed={candidate.seed} />
      </div>
    </div>
  </Modal>
{/if}

<style lang="sass">
  .viewer
    display: grid
    grid-template-columns: auto minmax(0, 1fr)
    align-items: start
    gap: var(--sp-4)

  @media (max-width: 640px)
    .viewer
      grid-template-columns: minmax(0, 1fr)

  .picture
    display: flex
    align-items: center
    justify-content: center
    max-width: 100%
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    overflow: hidden

    img
      display: block
      width: 100%
      height: 100%
      object-fit: contain

  .side
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

  .nav
    display: flex
    gap: var(--sp-1)

    .icon-btn:disabled
      opacity: 0.5
      cursor: default

  .final
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  a.btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    text-decoration: none

  .state-line
    margin: 0
    padding: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

    &.error
      color: var(--c-danger)

    .spinner
      width: 0.9rem
      height: 0.9rem
</style>
