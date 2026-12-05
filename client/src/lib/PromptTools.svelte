<script lang="ts">
  // Beside the label of a prompt: the words by their categories, a set kept of it, and with an
  // LLM on the server, the prompt converted into words or tags (on the edits, an instruction
  // into English too). They stand out of the order of
  // Tab, as their keys (Ctrl+/, Ctrl+S) reach them; the conversion is reached by Tab.
  import { converting } from "./convert.svelte";
  import { desk } from "./desk.svelte";
  import { fields, type FieldId } from "./fields.svelte";
  import Icon from "./Icon.svelte";
  import { panels } from "./panels.svelte";
  import { router } from "./router.svelte";

  let {
    id,
    onpresets,
    onloras,
    loraCount = 0,
  }: {
    id: FieldId;
    onpresets?: () => void;
    onloras?: () => void;
    loraCount?: number;
  } = $props();

  const converts = $derived(id === "positive" && desk.info?.llm === true);
</script>

<span class="tools">
  {#if id === "positive" && onpresets !== undefined}
    <button class="convert" type="button" data-presets onclick={onpresets}>
      プリセット
    </button>
  {/if}
  {#if id === "positive" && onloras !== undefined}
    <button class="convert" type="button" data-loras-open onclick={onloras}>
      {loraCount > 0 ? `LoRA (${loraCount})` : "LoRA"}
    </button>
  {/if}
  {#if converts}
    <button
      class="convert"
      type="button"
      disabled={converting.to !== null}
      aria-busy={converting.to === "words"}
      onclick={() => void converting.convert("words")}
    >
      {#if converting.to === "words"}<span class="spinner" aria-hidden="true"
        ></span>{/if}文章に
    </button>
    <button
      class="convert"
      type="button"
      disabled={converting.to !== null}
      aria-busy={converting.to === "tags"}
      onclick={() => void converting.convert("tags")}
    >
      {#if converting.to === "tags"}<span class="spinner" aria-hidden="true"
        ></span>{/if}タグに
    </button>
    {#if router.screen === "edit"}
      <button
        class="convert"
        type="button"
        disabled={converting.to !== null}
        aria-busy={converting.to === "instruction"}
        onclick={() => void converting.convert("instruction")}
      >
        {#if converting.to === "instruction"}<span
            class="spinner"
            aria-hidden="true"
          ></span>{/if}英語の指示に
      </button>
    {/if}
  {/if}
  <button
    class="icon-btn browse"
    type="button"
    tabindex="-1"
    aria-label="分類から語を選ぶ"
    title="分類から語を選ぶ"
    aria-expanded={panels.tags}
    onclick={() => {
      fields.last = id;
      if (panels.tags) {
        panels.closeTags();
      } else {
        panels.openTags(fields.element(id));
      }
    }}
  >
    <Icon name="book" />
  </button>
  <button
    class="icon-btn browse"
    type="button"
    tabindex="-1"
    aria-label="セットとして保存"
    title="セットとして保存"
    onclick={() => panels.save(id)}
  >
    <Icon name="bookmark" />
  </button>
</span>

<style lang="sass">
  // wrap cleanly within narrow panels and 320px viewports without horizontal overflow
  .tools
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: flex-end
    gap: var(--sp-1)
    min-width: 0
    max-width: 100%

  .browse
    width: 26px
    height: 26px
    color: var(--c-muted)

    :global(.icon)
      width: 18px
      height: 18px

  // a quiet button of words, as high as the icons beside it
  .convert
    display: inline-flex
    align-items: center
    gap: 2px
    height: 26px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-xs)
    white-space: nowrap
    cursor: pointer

    &:hover:not(:disabled)
      background: var(--c-hover-1)

    &:disabled
      opacity: 0.5
      cursor: default

    .spinner
      width: 12px
      height: 12px
</style>
