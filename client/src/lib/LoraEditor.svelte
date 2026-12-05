<script lang="ts">
  // A LoRA changed: the name a prompt writes it by, its own strength, its trained words, and
  // the family it is drawn with, which an undecided one waits for.
  import { untrack } from "svelte";

  import type { Lora } from "./api";
  import { loras } from "./loras.svelte";
  import Modal from "./Modal.svelte";
  import { FAMILIES } from "./models.svelte";

  let {
    lora,
    onclose,
    onsaved,
  }: {
    lora: Lora;
    onclose: () => void;
    onsaved: (lora: Lora) => void;
  } = $props();

  // what the dialog begins with, not followed afterwards
  const start = untrack(() => lora);
  let name = $state(start.name);
  // a number field binds a number, null while it is empty
  let strength = $state<number | null>(start.strength);
  let words = $state(start.trained_words.join("\n"));
  let family = $state(start.family ?? "");
  let failed = $state<string | null>(null);
  let saving = $state(false);

  async function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) {
      return;
    }
    const value = strength;
    if (value === null || !Number.isFinite(value) || Math.abs(value) > 5) {
      failed = "強度は−5から5で書いてください";
      return;
    }
    saving = true;
    failed = null;
    try {
      const saved = await loras.change(start.id, {
        name: name.trim(),
        strength: value,
        trained_words: words
          .split("\n")
          .map((word) => word.trim())
          .filter((word) => word !== ""),
        family: family === "" ? null : family,
      });
      onsaved(saved);
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    } finally {
      saving = false;
    }
  }
</script>

<Modal title="LoRAを変える" size="wide" {onclose}>
  <form class="lora-editor" {onsubmit} novalidate>
    <div class="field">
      <label class="label" for="lora-edit-name"
        >名前（プロンプトに書く名）</label
      >
      <input
        id="lora-edit-name"
        type="text"
        autocomplete="off"
        spellcheck="false"
        data-autofocus
        bind:value={name}
      />
    </div>
    <div class="field">
      <label class="label" for="lora-edit-strength">既定の強度（−5〜5）</label>
      <input
        id="lora-edit-strength"
        type="number"
        inputmode="decimal"
        step="0.1"
        min="-5"
        max="5"
        bind:value={strength}
      />
    </div>
    <div class="field">
      <label class="label" for="lora-edit-words"
        >トリガーワード（1行に1つ）</label
      >
      <textarea
        id="lora-edit-words"
        rows="3"
        spellcheck="false"
        bind:value={words}></textarea>
    </div>
    <div class="field">
      <label class="label" for="lora-edit-family">対象の系統</label>
      <select id="lora-edit-family" bind:value={family}>
        <option value="">未定（選ぶまで使えません）</option>
        {#each FAMILIES as [id, label] (id)}
          <option value={id}>{label}</option>
        {/each}
      </select>
    </div>
    {#if failed !== null}
      <p class="error" role="alert">保存できませんでした: {failed}</p>
    {/if}
    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>キャンセル</button>
      <button class="btn primary" type="submit" aria-busy={saving}>
        {#if saving}<span class="spinner" aria-hidden="true"></span>{/if}保存
      </button>
    </div>
  </form>
</Modal>

<style lang="sass">
  .lora-editor
    display: flex
    flex-direction: column
    gap: var(--sp-4)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500

  input, select, textarea
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
