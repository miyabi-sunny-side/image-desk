<script lang="ts">
  // Pictures chosen as files are brought onto the shelf.
  import { imports } from "./imports.svelte";

  let chooser = $state<HTMLInputElement | undefined>();

  function chosen(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    void imports.bring(input.files ?? []);
    input.value = "";
  }
</script>

<button
  class="btn small"
  type="button"
  aria-busy={imports.sending > 0}
  onclick={() => chooser?.click()}
>
  {#if imports.sending > 0}<span class="spinner" aria-hidden="true"
    ></span>{/if}取り込む
</button>
<input
  class="file"
  type="file"
  accept="image/png,image/jpeg,image/webp"
  multiple
  tabindex="-1"
  aria-hidden="true"
  data-import
  bind:this={chooser}
  onchange={chosen}
/>

<style lang="sass">
  .small
    padding: var(--sp-1) var(--sp-2)
    font-size: var(--fs-sm)

  .file
    display: none
</style>
