<script lang="ts">
  import { untrack } from "svelte";

  import { form } from "./draft.svelte";
  import Icon from "./Icon.svelte";
  import ModelPicker from "./ModelPicker.svelte";
  import { models } from "./models.svelte";
  import { dictionary } from "./dictionary.svelte";
  import { fields, type FieldId } from "./fields.svelte";
  import { panels } from "./panels.svelte";
  import PromptField from "./PromptField.svelte";
  import { go } from "./router.svelte";
  import SentPreview from "./SentPreview.svelte";

  // the size the chosen model recommends, once it is chosen
  $effect(() => {
    const model = models.list.find((one) => one.id === models.chosen);
    if (model !== undefined) {
      untrack(() => form.fit(model));
    }
  });

  /** A refusal of the desk for a LoRA the prompt names: told by the prompt. */
  const loraRefusal = $derived(
    form.refused?.startsWith("LoRA") === true
      ? `回せませんでした: ${form.refused}`
      : undefined,
  );

  // what is filled in is kept for the next visit
  $effect(() => {
    JSON.stringify(form.draft);
    untrack(() => form.keep());
  });

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    void form.submit(models.chosen);
  }
</script>

<form class="gacha-form" novalidate {onsubmit}>
  <ModelPicker />
  {#if form.errors.model !== undefined}
    <p class="error">{form.errors.model}</p>
  {/if}
  {#snippet browse(id: FieldId)}
    <span class="tools">
      <button
        class="icon-btn browse"
        type="button"
        aria-label="分類から語を選ぶ"
        title="分類から語を選ぶ"
        aria-expanded={panels.tags}
        onclick={() => {
          fields.last = id;
          panels.tags = !panels.tags;
        }}
      >
        <Icon name="book" />
      </button>
      <button
        class="icon-btn browse"
        type="button"
        aria-label="セットとして保存"
        title="セットとして保存"
        onclick={() => panels.save(id)}
      >
        <Icon name="bookmark" />
      </button>
    </span>
  {/snippet}
  <PromptField
    id="positive"
    label="プロンプト"
    rows={4}
    bind:value={form.draft.positive}
    bind:element={form.prompt}
    error={form.errors.positive ?? loraRefusal}
    aside={browse}
    model={models.chosen}
  />
  <PromptField
    id="negative"
    label="ネガティブ"
    rows={2}
    bind:value={form.draft.negative}
    aside={browse}
  />
  {#if dictionary.state === "ready" && dictionary.status?.installed === null}
    <p class="hint">
      タグの補完は辞典を取得すると使えます。<a
        href="/settings"
        onclick={(event) => {
          event.preventDefault();
          go("settings");
        }}>設定を開く</a
      >
    </p>
  {/if}
  <SentPreview
    model={models.chosen}
    positive={form.draft.positive}
    negative={form.draft.negative}
  />
  <div class="size">
    <div class="field">
      <label class="label" for="width">幅</label>
      <input
        id="width"
        type="number"
        inputmode="numeric"
        min="256"
        max="2048"
        step="16"
        bind:value={form.draft.width}
        aria-invalid={form.errors.width === undefined ? undefined : "true"}
        aria-describedby={form.errors.width === undefined
          ? undefined
          : "width-error"}
      />
    </div>
    <button
      class="icon-btn swap"
      type="button"
      aria-label="縦横を入れ替える"
      title="縦横を入れ替える"
      onclick={() => form.swap()}
    >
      <Icon name="arrow-left-right" />
    </button>
    <div class="field">
      <label class="label" for="height">高さ</label>
      <input
        id="height"
        type="number"
        inputmode="numeric"
        min="256"
        max="2048"
        step="16"
        bind:value={form.draft.height}
        aria-invalid={form.errors.height === undefined ? undefined : "true"}
        aria-describedby={form.errors.height === undefined
          ? undefined
          : "height-error"}
      />
    </div>
  </div>
  {#if form.errors.width !== undefined}
    <p class="error" id="width-error">{form.errors.width}</p>
  {/if}
  {#if form.errors.height !== undefined}
    <p class="error" id="height-error">{form.errors.height}</p>
  {/if}
  <div class="more">
    <div class="field">
      <label class="label" for="count">枚数</label>
      <input
        id="count"
        type="number"
        inputmode="numeric"
        min="1"
        max="100"
        step="1"
        bind:value={form.draft.count}
        aria-invalid={form.errors.count === undefined ? undefined : "true"}
        aria-describedby={form.errors.count === undefined
          ? undefined
          : "count-error"}
      />
    </div>
    <div class="field">
      <label class="label" for="seed">seed</label>
      <input
        id="seed"
        type="number"
        inputmode="numeric"
        min="0"
        step="1"
        placeholder="自動"
        bind:value={form.draft.seed}
        aria-invalid={form.errors.seed === undefined ? undefined : "true"}
        aria-describedby={form.errors.seed === undefined
          ? undefined
          : "seed-error"}
      />
    </div>
  </div>
  {#if form.errors.count !== undefined}
    <p class="error" id="count-error">{form.errors.count}</p>
  {/if}
  {#if form.errors.seed !== undefined}
    <p class="error" id="seed-error">{form.errors.seed}</p>
  {/if}
  <button class="btn primary" type="submit" aria-busy={form.sending}>
    {#if form.sending}<span class="spinner" aria-hidden="true"></span>{/if}回す
  </button>
  {#if form.refused !== null && loraRefusal === undefined}
    <p class="error" role="alert">投入できませんでした: {form.refused}</p>
  {/if}
</form>

<style lang="sass">
  .gacha-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    min-width: 0

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  input
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit

    &:focus-visible
      border-color: var(--c-accent)

    &[aria-invalid="true"]
      border-color: var(--c-danger)

    &::placeholder
      color: var(--c-muted)

  .size
    display: grid
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr)
    align-items: end
    gap: var(--sp-2)

  .swap
    margin-bottom: 4px

  .more
    display: grid
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr)
    gap: var(--sp-2)

  .primary
    min-height: 44px
    border-color: var(--c-accent)
    background: var(--c-accent)
    color: var(--c-surface-raised)
    font-weight: 600

    &:hover
      background: var(--c-accent)
      filter: brightness(1.08)

    .spinner
      border-color: var(--c-surface-raised)
      border-right-color: transparent

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  // the ways to the words by their categories and to a set, beside the label of a prompt
  .tools
    display: flex
    margin: -9px -8px -9px 0

  .browse
    color: var(--c-muted)

  // told only while there is no dictionary, out of the way
  .hint
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
