<script lang="ts">
  // The user's overrides: found and chosen by a search, listed the last changed first, each
  // edited or let go of.
  import { tick } from "svelte";

  import ConfirmModal from "./ConfirmModal.svelte";
  import { dictionary } from "./dictionary.svelte";
  import Icon from "./Icon.svelte";
  import OverrideEditor from "./OverrideEditor.svelte";
  import { overrides } from "./overrides.svelte";
  import TagSearch from "./TagSearch.svelte";

  /** The tag being edited. */
  let editing = $state<string | null>(null);
  /** The tag whose override is to be let go of, once that is confirmed. */
  let removing = $state<string | null>(null);
  let failed = $state<string | null>(null);

  // read again whenever the dictionary in use changes: what it says of each tag changes
  const inUse = $derived(dictionary.status?.installed?.built ?? null);
  $effect(() => {
    void inUse;
    void overrides.load();
  });

  /** Puts the keys on the row of tag `name`, else on the search. */
  async function focusRow(name: string) {
    await tick();
    const row = [...document.querySelectorAll<HTMLElement>("[data-override]")]
      .find((one) => one.dataset.override === name)
      ?.querySelector<HTMLElement>("button[data-edit]");
    (row ?? document.querySelector<HTMLElement>("#override-search"))?.focus();
  }

  function closed(name: string) {
    editing = null;
    void focusRow(name);
  }

  async function remove(name: string) {
    removing = null;
    failed = null;
    try {
      await overrides.remove(name);
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
    await focusRow(overrides.list[0]?.name ?? "");
  }
</script>

<section class="overrides" aria-labelledby="overrides-title">
  <h2 id="overrides-title">タグの上書き</h2>
  <TagSearch
    id="override-search"
    label="語を探して直す"
    onchoose={(name) => (editing = name)}
  />
  {#if failed !== null}
    <p class="error" role="alert">できませんでした: {failed}</p>
  {/if}
  {#if overrides.state === "error"}
    <div class="row">
      <p class="error">上書きの一覧を読み込めませんでした</p>
      <button class="btn" type="button" onclick={() => void overrides.load()}>
        再試行
      </button>
    </div>
  {:else if overrides.state === "ready" && overrides.list.length === 0}
    <p class="empty">上書きした語はまだありません</p>
  {:else}
    <ul class="list" aria-label="上書きした語">
      {#each overrides.list as tag (tag.name)}
        <li data-override={tag.name}>
          <div class="what">
            <span class="name">{tag.name}</span>
            <span class="values">
              {tag.ja ??
                "—"}{#if tag.reading !== null && tag.reading !== tag.ja}（{tag.reading}）{/if}
              <span class="slot">{tag.slot}</span>
            </span>
            {#if tag.dictionary !== null}
              <span class="said">
                辞典: {tag.dictionary.ja ??
                  "—"}{#if tag.dictionary.reading !== null && tag.dictionary.reading !== tag.dictionary.ja}（{tag
                    .dictionary.reading}）{/if}
                {tag.dictionary.slot ?? ""}
              </span>
            {:else}
              <span class="said">自分の語</span>
            {/if}
          </div>
          <div class="actions">
            <button
              class="icon-btn"
              type="button"
              data-edit
              aria-label="{tag.name} を直す"
              title="直す"
              onclick={() => (editing = tag.name)}
            >
              <Icon name="pencil" />
            </button>
            <button
              class="icon-btn"
              type="button"
              aria-label="{tag.name} の上書きを削除"
              title="上書きを削除"
              onclick={() => (removing = tag.name)}
            >
              <Icon name="trash" />
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if editing !== null}
  {@const name = editing}
  <OverrideEditor {name} onclose={() => closed(name)} />
{/if}

{#if removing !== null}
  {@const name = removing}
  <ConfirmModal
    title="上書きを削除"
    message="{name} の上書きを削除します。辞典の値に戻ります。"
    action="削除する"
    onconfirm={() => void remove(name)}
    onclose={() => {
      removing = null;
      void focusRow(name);
    }}
  />
{/if}

<style lang="sass">
  .overrides
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  h2
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

  .empty
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .list
    display: flex
    flex-direction: column
    margin: 0
    padding: 0
    list-style: none

    li
      display: flex
      align-items: flex-start
      gap: var(--sp-2)
      padding: var(--sp-2) 0
      border-top: 1px solid var(--c-border)

      &:last-child
        border-bottom: 1px solid var(--c-border)

  .what
    flex: 1
    display: flex
    flex-direction: column
    min-width: 0

  .name
    font-size: var(--fs-md)
    font-weight: 500
    overflow-wrap: anywhere

  .values
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  .slot, .said
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .slot
    margin-left: var(--sp-2)

  .said
    overflow-wrap: anywhere

  .actions, .row
    display: flex
    flex-shrink: 0
    gap: var(--sp-1)

  .row
    align-items: center
    flex-wrap: wrap

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
