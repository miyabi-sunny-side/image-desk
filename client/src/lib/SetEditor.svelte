<script lang="ts">
  // A prompt set kept or changed: its label, its reading, and its prompt, written with the
  // candidates as a prompt is. A label another set has is refused, and told so.
  import { tick, untrack } from "svelte";

  import {
    Refused,
    createSet,
    updateSet,
    type PromptSet,
    type SetCategory,
  } from "./api";
  import Modal from "./Modal.svelte";
  import { SET_CATEGORIES } from "./presets";
  import PromptField from "./PromptField.svelte";
  import { kept } from "./prompting";

  let {
    set = null,
    body: given = "",
    onclose,
  }: {
    /** The set changed, null for a new one. */
    set?: PromptSet | null;
    /** The prompt a new set begins with. */
    body?: string;
    /** Closes it; `saved` the set kept, if one was. */
    onclose: (saved: PromptSet | null) => void;
  } = $props();

  // what the dialog begins with, not followed afterwards
  const start = untrack(() => ({ set, given }));
  let label = $state(start.set?.label ?? "");
  let reading = $state(start.set?.reading ?? "");
  let category = $state<SetCategory>(start.set?.category ?? "other");
  let body = $state(start.set?.body ?? start.given);
  let errors = $state<{ label?: string; reading?: string; body?: string }>({});
  let failed = $state<string | null>(null);
  let saving = $state(false);

  $effect(() => {
    void tick().then(() => document.getElementById("set-label")?.focus());
  });

  let form = $state<HTMLFormElement | undefined>();

  /** Ctrl+Enter keeps it from any field, and Enter from a line field; the Enter of an IME
   * that composes (told by either sign a browser gives) keeps nothing. */
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Enter") {
      return;
    }
    const line =
      event.target instanceof HTMLElement && event.target.tagName === "INPUT";
    if (event.isComposing || event.keyCode === 229) {
      if (line) {
        event.preventDefault();
      }
      return;
    }
    if (event.ctrlKey || event.metaKey || line) {
      event.preventDefault();
      form?.requestSubmit();
    }
  }

  async function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) {
      return;
    }
    errors = {};
    failed = null;
    if (label.trim() === "") {
      errors = { label: "ラベルを書いてください" };
    } else if (kept(body) === "") {
      errors = { body: "中身を書いてください" };
    }
    if (Object.keys(errors).length > 0) {
      return;
    }
    saving = true;
    const asked = {
      label: label.trim(),
      body: kept(body),
      category,
      ...(reading.trim() === "" ? {} : { reading: reading.trim() }),
    };
    try {
      const kept =
        start.set === null
          ? await createSet(asked)
          : await updateSet(start.set.id, asked);
      onclose(kept);
    } catch (error) {
      if (error instanceof Refused && error.status === 409) {
        errors = {
          label: "同じラベルのセットがあります。別のラベルにしてください",
        };
      } else if (
        error instanceof Refused &&
        error.status === 400 &&
        error.message.startsWith("reading")
      ) {
        errors = { reading: "読みはかなで書いてください" };
      } else {
        failed = error instanceof Error ? error.message : String(error);
      }
    } finally {
      saving = false;
    }
  }
</script>

<Modal
  title={start.set === null ? "セットとして保存" : "セットを変える"}
  size="wide"
  onclose={() => onclose(null)}
>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form class="set-editor" {onsubmit} {onkeydown} novalidate bind:this={form}>
    <div class="field">
      <label class="label" for="set-label">ラベル</label>
      <input
        id="set-label"
        type="text"
        autocomplete="off"
        data-autofocus
        bind:value={label}
        aria-invalid={errors.label === undefined ? undefined : "true"}
        aria-describedby={errors.label === undefined
          ? undefined
          : "set-label-error"}
      />
      {#if errors.label !== undefined}
        <p class="error" id="set-label-error">{errors.label}</p>
      {/if}
    </div>
    <div class="field">
      <label class="label" for="set-reading">読み（かな・任意）</label>
      <input
        id="set-reading"
        type="text"
        autocomplete="off"
        bind:value={reading}
        aria-invalid={errors.reading === undefined ? undefined : "true"}
        aria-describedby={errors.reading === undefined
          ? undefined
          : "set-reading-error"}
      />
      {#if errors.reading !== undefined}
        <p class="error" id="set-reading-error">{errors.reading}</p>
      {/if}
    </div>
    <div class="field">
      <label class="label" for="set-category">カテゴリ</label>
      <select id="set-category" bind:value={category}>
        {#each SET_CATEGORIES as one (one.value)}
          <option value={one.value}>{one.label}</option>
        {/each}
      </select>
    </div>
    <PromptField
      id="set-body"
      label="中身"
      rows={4}
      bind:value={body}
      error={errors.body}
    />
    {#if failed !== null}
      <p class="error" role="alert">保存できませんでした: {failed}</p>
    {/if}
    <div class="actions">
      <button class="btn" type="button" onclick={() => onclose(null)}>
        キャンセル
      </button>
      <button class="btn primary" type="submit" aria-busy={saving}>
        {#if saving}<span class="spinner" aria-hidden="true"></span>{/if}保存
      </button>
    </div>
  </form>
</Modal>

<style lang="sass">
  .set-editor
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
    line-height: 1.2

  input, select
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:focus-visible
      border-color: var(--c-accent)

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
