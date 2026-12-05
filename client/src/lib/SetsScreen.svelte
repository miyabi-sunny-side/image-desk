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

<section class="screen sets" aria-labelledby="sets-title">
  <div class="screen-bar">
    <h1 id="sets-title">プロンプトセット</h1>
    <div class="end">
      <button
        class="btn primary compact"
        type="button"
        data-new-set
        onclick={() => (editing = null)}
      >
        <Icon name="plus" />新しいセット
      </button>
    </div>
  </div>
  {#if failed !== null}
    <p class="msg error" role="alert">できませんでした: {failed}</p>
  {/if}
  {#if reading === "loading"}
    <p class="msg">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if reading === "error"}
    <p class="msg">
      読み込めませんでした
      <button class="btn compact" type="button" onclick={() => void load()}
        >再試行</button
      >
    </p>
  {:else if sets.length === 0}
    <p class="msg">
      セットはまだありません。プロンプトの欄で Ctrl+S
      を押すと、書いた語をセットにできます
    </p>
  {:else}
    <ul class="card lines">
      {#each sets as set (set.id)}
        <li data-set={set.id}>
          <div class="text">
            <p class="name">
              {set.label}{#if set.reading !== null}<span class="reading"
                  >{set.reading}</span
                >{/if}
            </p>
            <p class="body">{set.body}</p>
            <p class="meta">{onDate(set.updated)}</p>
          </div>
          <div class="actions">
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
              class="icon-btn danger"
              type="button"
              data-remove
              aria-label="「{set.label}」を消す"
              title="消す"
              onclick={() => (removing = set)}
            >
              <Icon name="trash" />
            </button>
          </div>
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
  .body
    display: -webkit-box
    margin: 0
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
