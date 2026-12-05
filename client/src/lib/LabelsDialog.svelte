<script lang="ts">
  // The labels of the album, each renamed or let go of: let go of, it is taken off its
  // pictures, which stay in the album. A name another label has is refused, and told.
  import { tick } from "svelte";

  import { Refused, deleteLabel, renameLabel, type Label } from "./api";
  import { album } from "./album.svelte";
  import ConfirmModal from "./ConfirmModal.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let renaming = $state<Label | null>(null);
  let name = $state("");
  let reading = $state("");
  let error = $state<string | null>(null);
  let removing = $state<Label | null>(null);
  let failed = $state<string | null>(null);

  async function focusRow(id: number | null, control: string) {
    await tick();
    (
      (id === null
        ? null
        : document.querySelector<HTMLElement>(
            `[data-label-row="${id}"] [${control}]`,
          )) ?? document.querySelector<HTMLElement>("[data-labels-close]")
    )?.focus();
  }

  function rename(label: Label) {
    renaming = label;
    name = label.name;
    reading = label.reading ?? "";
    error = null;
    void tick().then(() => document.getElementById("label-rename")?.focus());
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const label = renaming;
    if (label === null) {
      return;
    }
    if (name.trim() === "") {
      error = "名前を書いてください";
      return;
    }
    try {
      await renameLabel(
        label.id,
        name.trim(),
        reading.trim() === "" ? undefined : reading.trim(),
      );
      renaming = null;
      await album.load();
      await focusRow(label.id, "data-rename");
    } catch (refused) {
      error =
        refused instanceof Refused && refused.status === 409
          ? "同じ名前のラベルがあります。別の名前にしてください"
          : refused instanceof Error
            ? refused.message
            : String(refused);
    }
  }

  async function remove(label: Label) {
    removing = null;
    failed = null;
    try {
      await deleteLabel(label.id);
    } catch (refused) {
      failed = refused instanceof Error ? refused.message : String(refused);
    }
    await album.load();
    await focusRow(album.labels[0]?.id ?? null, "data-rename");
  }
</script>

<Modal title="ラベルを整える" size="wide" {onclose}>
  <div class="manage">
    {#if album.labels.length === 0}
      <p class="muted">
        ラベルはまだありません。アルバムの絵を選んで「ラベル…」で貼れます
      </p>
    {:else}
      <ul class="list">
        {#each album.labels as label (label.id)}
          <li data-label-row={label.id}>
            {#if renaming?.id === label.id}
              <form class="rename" onsubmit={save} novalidate>
                <input
                  id="label-rename"
                  type="text"
                  aria-label="新しい名前"
                  maxlength="100"
                  bind:value={name}
                  aria-invalid={error === null ? undefined : "true"}
                />
                <input
                  type="text"
                  aria-label="読み（かな・任意）"
                  placeholder="読み（任意）"
                  bind:value={reading}
                />
                <button class="btn" type="submit">保存</button>
                <button
                  class="btn"
                  type="button"
                  onclick={() => {
                    renaming = null;
                    void focusRow(label.id, "data-rename");
                  }}>やめる</button
                >
                {#if error !== null}
                  <p class="error">{error}</p>
                {/if}
              </form>
            {:else}
              <span class="text">
                <span class="name">{label.name}</span>
                {#if label.reading !== null}<span class="reading"
                    >{label.reading}</span
                  >{/if}
                <span class="count">{label.count}枚</span>
              </span>
              <button
                class="icon-btn"
                type="button"
                data-rename
                aria-label="ラベル「{label.name}」の名前を変える"
                title="名前を変える"
                onclick={() => rename(label)}
              >
                <Icon name="pencil" />
              </button>
              <button
                class="icon-btn danger"
                type="button"
                data-delete-label
                aria-label="ラベル「{label.name}」を消す"
                title="消す"
                onclick={() => (removing = label)}
              >
                <Icon name="trash" />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
    {#if failed !== null}
      <p class="error" role="alert">できませんでした: {failed}</p>
    {/if}
    <div class="actions">
      <button class="btn" type="button" data-labels-close onclick={onclose}
        >閉じる</button
      >
    </div>
  </div>
</Modal>

{#if removing !== null}
  {@const label = removing}
  <ConfirmModal
    title="ラベルを消す"
    message={`ラベル「${label.name}」を${label.count}枚の絵からはがして消します。絵はアルバムに残ります。`}
    action="消す"
    onconfirm={() => void remove(label)}
    onclose={() => {
      const id = label.id;
      removing = null;
      void focusRow(id, "data-delete-label");
    }}
  />
{/if}

<style lang="sass">
  .manage
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  p
    margin: 0

  .muted
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

    li
      display: flex
      align-items: center
      gap: var(--sp-1)
      min-height: 52px
      padding: var(--sp-1) 0
      border-bottom: 1px solid var(--c-border)

  .text
    display: flex
    flex: 1
    flex-wrap: wrap
    align-items: baseline
    gap: 0 var(--sp-2)
    min-width: 0

  .name
    font-weight: 600
    overflow-wrap: anywhere

  .reading, .count
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .rename
    display: flex
    flex: 1
    flex-wrap: wrap
    gap: var(--sp-2)

    input
      flex: 1 1 140px
      min-width: 0
      min-height: 40px
      padding: var(--sp-1) var(--sp-2)
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-sm)
      background: var(--c-input)
      color: var(--c-on-surface)
      font: inherit

      &[aria-invalid="true"]
        border-color: var(--c-danger)

    .error
      flex-basis: 100%

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
</style>
