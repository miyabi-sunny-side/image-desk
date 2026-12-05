<script lang="ts">
  // The prompt sets: listed the last changed first, each changed or let go of, and new ones
  // kept. What is kept is what the candidates of a prompt offer at once.
  import { tick } from "svelte";

  import { deleteSet, fetchSets, seedSets, type PromptSet } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import Icon from "./Icon.svelte";
  import { PICKER_TABS, categoryLabel, type PresetTab } from "./presets";
  import Segments from "./Segments.svelte";
  import SetEditor from "./SetEditor.svelte";
  import { onDate } from "./words";

  let title = $state<HTMLElement | undefined>();
  let sets = $state<PromptSet[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  let tab = $state<PresetTab>("all");
  /** The set being changed, null for a new one. */
  let editing = $state<PromptSet | null | undefined>(undefined);
  let removing = $state<PromptSet | null>(null);
  let failed = $state<string | null>(null);
  let seeding = $state(false);
  let seededNote = $state<string | null>(null);

  const visible = $derived(
    tab === "all" ? sets : sets.filter((set) => set.category === tab),
  );

  async function seed() {
    if (seeding) {
      return;
    }
    seeding = true;
    failed = null;
    seededNote = null;
    try {
      const result = await seedSets();
      await load();
      seededNote =
        result.added > 0
          ? `定番プリセットを${result.added}件取り込みました`
          : "定番プリセットはすべて取り込み済みです";
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    } finally {
      seeding = false;
    }
  }

  async function load() {
    try {
      sets = await fetchSets();
      reading = "ready";
    } catch {
      reading = "error";
    }
  }

  $effect(() => {
    title?.focus({ preventScroll: true });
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
    <h1 id="sets-title" tabindex="-1" bind:this={title}>プロンプトセット</h1>
    <div class="end">
      <button
        class="btn compact"
        type="button"
        data-seed-sets
        disabled={seeding}
        aria-busy={seeding}
        onclick={() => void seed()}
      >
        {#if seeding}<span class="spinner" aria-hidden="true"
          ></span>{/if}定番を取り込む
      </button>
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
  <div class="filter-bar">
    <Segments
      kind="tabs"
      label="カテゴリで絞り込む"
      options={PICKER_TABS}
      value={tab}
      onchoose={(value) => (tab = value)}
    />
  </div>
  {#if seededNote !== null}
    <p class="msg" role="status">{seededNote}</p>
  {/if}
  {#if failed !== null}
    <p class="msg error" role="alert">できませんでした: {failed}</p>
  {/if}
  {#if reading === "loading"}
    <p class="msg">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if reading === "error"}
    <p class="msg error" role="alert">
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
  {:else if visible.length === 0}
    <p class="msg">このカテゴリのセットはまだありません</p>
  {:else}
    <ul class="card lines">
      {#each visible as set (set.id)}
        <li data-set={set.id}>
          <div class="text">
            <p class="name">
              {set.label}{#if set.reading !== null}<span class="reading"
                  >{set.reading}</span
                >{/if}<span class="badge">{categoryLabel(set.category)}</span>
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
  .filter-bar
    display: flex
    overflow-x: auto

  .badge
    display: inline-block
    margin-left: var(--sp-2)
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 400
    vertical-align: middle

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
