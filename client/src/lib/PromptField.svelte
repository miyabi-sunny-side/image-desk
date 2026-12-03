<script lang="ts">
  // A prompt of the gacha form: the field the tags will be completed in later. The keys
  // that draw (Ctrl+Enter) and leave it (Escape) are the page's, and pass through.
  let {
    id,
    label,
    value = $bindable(""),
    rows = 3,
    error,
    element = $bindable(null),
  }: {
    id: string;
    label: string;
    value?: string;
    rows?: number;
    error?: string;
    element?: HTMLTextAreaElement | null;
  } = $props();
</script>

<div class="field">
  <label class="label" for={id}>{label}</label>
  <textarea
    {id}
    {rows}
    bind:value
    bind:this={element}
    spellcheck="false"
    aria-invalid={error === undefined ? undefined : "true"}
    aria-describedby={error === undefined ? undefined : `${id}-error`}
  ></textarea>
  {#if error !== undefined}
    <p class="error" id="{id}-error">{error}</p>
  {/if}
</div>

<style lang="sass">
  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  textarea
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit
    line-height: 1.5
    resize: vertical

    &:focus-visible
      border-color: var(--c-accent)

    &[aria-invalid="true"]
      border-color: var(--c-danger)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
