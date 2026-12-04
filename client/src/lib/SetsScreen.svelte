<script lang="ts">
  // The prompt sets: listed the last changed first, each changed or let go of, and new ones
  // kept. What is kept is what the candidates of a prompt offer at once.
  import { tick } from "svelte";

  import { deleteSet, fetchSets, type PromptSet } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import Icon from "./Icon.svelte";
  import SetEditor from "./SetEditor.svelte";
  import { onDate } from "./words";

  let sets = $state<PromptSet[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  /** The set being changed, null for a new one. */
  let editing = $state<PromptSet | null | undefined>(undefined);
  let removing = $state<PromptSet | null>(null);
  let failed = $state<string | null>(null);

  async function load() {
    try {
      sets = await fetchSets();
      reading = "ready";
    } catch {
      reading = "error";
    }
  }

  $effect(() => {
    void load();
  });

  /** Puts the keys on the row of set `id`, else on the button of a new one. */
  async function focusRow(id: number | null) {
    await tick();
    const row =
      id === null
        ? null
        : document.querySelector<HTMLElement>(`[data-set="${id}"] [data-edit]`);
    (row ?? document.querySelector<HTMLElement>("[data-new-set]"))?.focus();
  }

  async function closed(saved: PromptSet | null, was: PromptSet | null) {
    editing = undefined;
    if (saved !== null) {
      await load();
    }
    await focusRow(saved?.id ?? was?.id ?? null);
  }

  async function remove(set: PromptSet) {
    removing = null;
    failed = null;
    const index = sets.findIndex((one) => one.id === set.id);
    try {
      await deleteSet(set.id);
      await load();
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
    await focusRow(sets[Math.min(index, sets.length - 1)]?.id ?? null);
  }
</script>

<section class="sets" aria-labelledby="sets-title">
  <div class="head">
    <h1 id="sets-title">プロンプトセット</h1>
    <button
      class="btn"
      type="button"
      data-new-set
      onclick={() => (editing = null)}
    >
      <Icon name="plus" />新しいセット
    </button>
  </div>
  {#if failed !== null}
    <p class="error" role="alert">できませんでした: {failed}</p>
  {/if}
  {#if reading === "loading"}
    <p class="state-line">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if reading === "error"}
    <p class="state-line">
      読み込めませんでした
      <button class="btn" type="button" onclick={() => void load()}
        >再試行</button
      >
    </p>
  {:else if sets.length === 0}
    <p class="state-line">
      セットはまだありません。プロンプトの欄で Ctrl+S
      を押すと、書いた語をセットにできます
    </p>
  {:else}
    <ul class="list">
      {#each sets as set (set.id)}
        <li data-set={set.id}>
          <div class="text">
            <p class="label">
              {set.label}{#if set.reading !== null}<span class="reading"
                  >{set.reading}</span
                >{/if}
            </p>
            <p class="body">{set.body}</p>
            <p class="updated">{onDate(set.updated)}</p>
          </div>
          <button
            class="icon-btn"
            type="button"
            data-edit
            aria-label="「{set.label}」を変える"
            title="変える"
            onclick={() => (editing = set)}
          >
            <Icon name="pencil" />
          </button>
          <button
            class="icon-btn"
            type="button"
            data-remove
            aria-label="「{set.label}」を消す"
            title="消す"
            onclick={() => (removing = set)}
          >
            <Icon name="trash" />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if editing !== undefined}
  {@const was = editing}
  <SetEditor set={was} onclose={(saved) => void closed(saved, was)} />
{/if}

{#if removing !== null}
  {@const set = removing}
  <ConfirmModal
    title="セットを消す"
    message={`「${set.label}」を消します。`}
    action="消す"
    onconfirm={() => void remove(set)}
    onclose={() => {
      // read before the dialog goes, with what it holds
      const id = set.id;
      removing = null;
      void tick().then(() =>
        document
          .querySelector<HTMLElement>(`[data-set="${id}"] [data-remove]`)
          ?.focus(),
      );
    }}
  />
{/if}

<style lang="sass">
  .sets
    display: flex
    flex-direction: column
    gap: var(--sp-4)
    width: 100%
    max-width: 720px
    margin: 0 auto

  .head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)

  .head .btn
    display: inline-flex
    flex-shrink: 0
    align-items: center
    gap: var(--sp-1)

  h1
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

  li
    display: flex
    align-items: center
    gap: var(--sp-1)
    padding: var(--sp-3) 0
    border-bottom: 1px solid var(--c-border)

  .text
    flex: 1
    min-width: 0

  p
    margin: 0

  .label
    font-weight: 600

  .reading
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 400

  .body
    display: -webkit-box
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .updated
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .state-line
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
