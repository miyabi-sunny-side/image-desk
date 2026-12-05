<script lang="ts">
  // What the page tells of the desk wherever it is: what runs in the background while it
  // runs, else what stands until it is changed, each a quiet button to where it is changed.
  import Icon from "./Icon.svelte";

  let {
    activity = null,
    standing = [],
  }: {
    /** What runs in the background (a fetch of the dictionary, of a LoRA). */
    activity?: string | null;
    /** States that stay until they are changed (the queue held, pictures in the inbox). */
    standing?: { label: string; icon: string; onopen: () => void }[];
  } = $props();
</script>

{#if activity !== null}
  <span class="status tabular-nums" role="status">
    <span class="spinner" aria-hidden="true"></span><span class="told"
      >{activity}</span
    >
  </span>
{:else if standing.length > 0}
  <span class="status standing tabular-nums" role="status">
    {#each standing as one (one.label)}
      <button class="standing-link" type="button" onclick={one.onopen}>
        <Icon name={one.icon} /><span class="told">{one.label}</span>
      </button>
    {/each}
  </span>
{/if}

<style lang="sass">
  // told at the end of its bar, cut short where the window leaves it no room
  .status
    display: flex
    align-items: center
    min-width: 0
    margin-left: auto
    color: var(--c-muted)
    font-size: var(--fs-sm)
    white-space: nowrap

    .spinner
      flex-shrink: 0
      width: 0.9rem
      height: 0.9rem

  .told
    min-width: 0
    overflow: hidden
    text-overflow: ellipsis

  .standing
    gap: var(--sp-1)

  .standing-link
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-width: 0
    min-height: 32px
    padding: 0 var(--sp-2)
    border: none
    border-radius: var(--radius-sm)
    background: transparent
    color: var(--c-muted)
    font: inherit
    white-space: nowrap
    cursor: pointer

    :global(.icon)
      flex-shrink: 0
      width: 16px
      height: 16px

    &:hover
      background: var(--c-hover-1)
      color: var(--c-on-surface)
</style>
