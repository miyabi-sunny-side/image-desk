<script lang="ts">
  // The user's Japanese name, reading and slot of a tag, beside what the dictionary says; a
  // field left empty is the dictionary's. Without a tag, a word of the user's own is made.
  import { tick } from "svelte";

  import { Refused, fetchTagEntry, type TagDetail } from "./api";
  import Modal from "./Modal.svelte";
  import { overrides } from "./overrides.svelte";
  import { categoryName, slotName } from "./slots";

  let {
    name,
    onclose,
  }: {
    /** The tag edited, null for a word of the user's own to make. */
    name: string | null;
    /** Closes it; `saved` when what was kept changed. */
    onclose: (saved: boolean) => void;
  } = $props();

  /** The name of the word made. */
  let made = $state("");

  let detail = $state<TagDetail | null>(null);
  let failed = $state<string | null>(null);
  let saving = $state(false);
  let ja = $state("");
  let reading = $state("");
  let slot = $state("");

  $effect(() => {
    void overrides.loadCategories();
    if (name === null) {
      void tick().then(() => document.getElementById("override-name")?.focus());
      return;
    }
    fetchTagEntry(name)
      .then(async (read) => {
        detail = read;
        ja = read.override?.ja ?? "";
        reading = read.override?.reading ?? "";
        slot = read.override?.slot ?? "";
        // the dialog opened before the form was there: the keys go to its first field
        await tick();
        document.getElementById("override-ja")?.focus();
      })
      .catch((error: unknown) => {
        failed =
          error instanceof Refused && error.status === 404
            ? "この語は辞典にありません"
            : error instanceof Error
              ? error.message
              : String(error);
      });
  });

  async function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) {
      return;
    }
    saving = true;
    failed = null;
    try {
      if (name === null) {
        await overrides.make(made, { ja, reading, slot });
      } else {
        await overrides.save(name, { ja, reading, slot });
      }
      onclose(true);
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    } finally {
      saving = false;
    }
  }

  /** Lets go of what the user said of the tag: the dictionary's values stand again. */
  async function letGo() {
    if (name === null || saving) {
      return;
    }
    saving = true;
    failed = null;
    try {
      await overrides.remove(name);
      onclose(true);
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    } finally {
      saving = false;
    }
  }

  /** What the dictionary says of `field`, for the side of the field. */
  function said(field: "ja" | "reading" | "slot"): string {
    if (detail === null) {
      return "";
    }
    if (detail.dictionary === null) {
      return "なし（自分の語）";
    }
    return detail.dictionary[field] ?? "なし";
  }
</script>

<Modal
  title={name ?? "自分の語を作る"}
  size="wide"
  onclose={() => onclose(false)}
>
  {#if name !== null && detail === null && failed === null}
    <p class="state-line">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else}
    <form class="editor" {onsubmit} data-editor>
      {#if name === null}
        <div class="field">
          <label class="label" for="override-name">名前（英語のタグ名）</label>
          <input
            id="override-name"
            type="text"
            autocomplete="off"
            required
            bind:value={made}
          />
        </div>
      {:else}
        <p class="hint">空にした欄は辞典の値になります。</p>
      {/if}
      <div class="field">
        <label class="label" for="override-ja">日本語の名前</label>
        <input
          id="override-ja"
          type="text"
          autocomplete="off"
          data-autofocus
          bind:value={ja}
          placeholder={detail?.dictionary?.ja ?? ""}
        />
        {#if name !== null}<p class="said">辞典: {said("ja")}</p>{/if}
      </div>
      <div class="field">
        <label class="label" for="override-reading">読み（かな）</label>
        <input
          id="override-reading"
          type="text"
          autocomplete="off"
          bind:value={reading}
          placeholder={detail?.dictionary?.reading ?? ""}
        />
        {#if name !== null}<p class="said">辞典: {said("reading")}</p>{/if}
      </div>
      <div class="field">
        <label class="label" for="override-slot">分類</label>
        <select id="override-slot" bind:value={slot}>
          <option value="">{name === null ? "選ばない" : "辞典のまま"}</option>
          {#each overrides.categories as category (category.id)}
            <optgroup label={categoryName(category.id)}>
              {#each category.slots as one (one.id)}
                <option value={one.id}>{slotName(one.id)}</option>
              {/each}
            </optgroup>
          {/each}
          {#if slot !== "" && !overrides.categories.some( (category) => category.slots.some((one) => one.id === slot) )}
            <option value={slot}>{slot}</option>
          {/if}
        </select>
        {#if name !== null}<p class="said">辞典: {said("slot")}</p>{/if}
      </div>
      {#if failed !== null}
        <p class="error" role="alert">保存できませんでした: {failed}</p>
      {/if}
      <div class="actions">
        {#if detail?.override !== null && detail?.override !== undefined && name !== null}
          <button
            class="btn danger letgo"
            type="button"
            onclick={() => void letGo()}
          >
            上書きを外す
          </button>
        {/if}
        <button class="btn" type="button" onclick={() => onclose(false)}>
          キャンセル
        </button>
        <button class="btn primary" type="submit" aria-busy={saving}>
          {#if saving}<span class="spinner" aria-hidden="true"></span>{/if}保存
        </button>
      </div>
    </form>
  {/if}
</Modal>

<style lang="sass">
  .editor
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .hint, .said
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  input, select
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:focus-visible
      border-color: var(--c-accent)

    &::placeholder
      color: var(--c-muted)

  .said
    overflow-wrap: anywhere

  // letting go stands apart, at the start
  .letgo
    margin-right: auto

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)

  .btn
    display: inline-flex
    align-items: center

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  .state-line
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
