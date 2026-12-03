<script lang="ts">
  import { Refused, fetchFinal, finalPicture, type Final } from "./api";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import Recipe from "./RecipeList.svelte";
  import { stateName } from "./words";

  let { id, onclose }: { id: number; onclose: () => void } = $props();

  // one older than the finished pictures listed is read by itself, again on each change
  let alone = $state<Final | null>(null);
  const listed = $derived(feed.finals.find((final) => final.id === id) ?? null);
  const final = $derived(listed ?? alone);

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

  /** Whether the picture is shown at its own size, to be looked over part by part. */
  let whole = $state(false);
  let confirming = $state(false);
  let failed = $state<string | null>(null);
  let keep = $state<HTMLButtonElement | undefined>();

  $effect(() => {
    if (confirming) {
      keep?.focus();
    }
  });

  async function act(what: () => Promise<void>) {
    failed = null;
    try {
      await what();
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
  }

  async function remove() {
    await act(async () => {
      await feed.removeFinal(id);
      onclose();
    });
  }
</script>

{#if final !== null}
  <Modal title="本番 seed {final.seed}" size="full" {onclose}>
    <div class="final-viewer" data-viewer="final" data-state={final.state}>
      {#if final.state === "done"}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div
          class="frame"
          class:whole
          style:width={whole
            ? undefined
            : `calc((80dvh - 100px) * ${final.recipe.settings.width} / ${final.recipe.settings.height})`}
          tabindex={whole ? 0 : -1}
          aria-label={whole ? "原寸の本番" : undefined}
          role={whole ? "region" : undefined}
        >
          <img
            src={finalPicture(final.id)}
            alt="本番 seed {final.seed}"
            width={final.recipe.settings.width}
            height={final.recipe.settings.height}
          />
        </div>
      {:else}
        <p class="state-line" class:error={final.state === "failed"}>
          {#if final.state === "running"}
            <span class="spinner" aria-hidden="true"></span>
          {/if}
          {stateName(final.state)}{#if final.error !== null}: {final.error}{/if}
        </p>
      {/if}
      <div class="side">
        <div class="actions">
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
          {/if}
          {#if final.state === "waiting" || final.state === "running"}
            <button
              class="btn"
              type="button"
              onclick={() => void act(() => feed.cancelFinal(final.id))}
            >
              取り消し
            </button>
          {/if}
          <button
            class="btn"
            type="button"
            disabled={confirming}
            onclick={() => (confirming = true)}
          >
            <Icon name="trash" />削除
          </button>
        </div>
        {#if confirming}
          <div class="confirm" role="group" aria-label="削除の確認">
            <p>この本番の PNG を削除します。</p>
            <button
              class="btn"
              type="button"
              bind:this={keep}
              onclick={() => (confirming = false)}
            >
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
          <p class="state-line error" role="alert">
            できませんでした: {failed}
          </p>
        {/if}
        <Recipe recipe={final.recipe} seed={final.seed} />
      </div>
    </div>
  </Modal>
{/if}

<style lang="sass">
  // the picture beside what it was drawn from, as high as the window lets it be; one above
  // the other in a narrow window
  .final-viewer
    display: grid
    grid-template-columns: minmax(0, auto) 300px
    align-items: start
    gap: var(--sp-4)

  @media (max-width: 760px)
    .final-viewer
      grid-template-columns: minmax(0, 1fr)

  .side
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

  // fitted, the frame is as wide as the picture is at the height the window lets it have
  .frame
    max-width: 100%
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    overflow: hidden

    img
      display: block
      width: 100%
      height: auto

    &.whole
      max-height: calc(80dvh - 100px)
      overflow: auto

      img
        width: auto
        max-width: none

  .actions, .confirm
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .confirm p
    flex-basis: 100%
    margin: 0
    font-size: var(--fs-sm)

  .btn[aria-pressed="true"]
    border-color: var(--c-accent)
    background: var(--c-accent-subtle)

  .btn:disabled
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
    color: var(--c-muted)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

    &.error
      color: var(--c-danger)

    .spinner
      width: 0.9rem
      height: 0.9rem
</style>
