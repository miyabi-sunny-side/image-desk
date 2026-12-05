<script lang="ts">
  import { ALL_GROUPS, GROUPS, shortcuts } from "./keys";
  import Modal from "./Modal.svelte";
  import { onMac } from "./platform";

  let {
    screen = "gacha",
    all: showAll = false,
    onclose,
  }: {
    screen?: keyof typeof GROUPS;
    /** When true, lists all major shortcut groups rather than only the current screen's. */
    all?: boolean;
    onclose: () => void;
  } = $props();

  // the keys of the screen shown (or all major groups when opened from Settings), of the system the page runs on
  const list = $derived(
    shortcuts(onMac(), screen === "edit" ? "edit" : "gacha"),
  );
  const groups = $derived(
    (showAll ? ALL_GROUPS : GROUPS[screen]).map((group) => ({
      group,
      shortcuts: list.filter((shortcut) => shortcut.group === group),
    })),
  );
</script>

<Modal title="キー操作" {onclose}>
  {#each groups as { group, shortcuts } (group)}
    <h3>{group}</h3>
    <dl>
      {#each shortcuts as shortcut (shortcut.keys.join())}
        <dt>
          {#each shortcut.keys as key (key)}<kbd>{key}</kbd>{/each}
        </dt>
        <dd>{shortcut.description}</dd>
      {/each}
    </dl>
  {/each}
</Modal>

<style lang="sass">
  h3
    margin: var(--sp-3) 0 var(--sp-1)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 500

    &:first-of-type
      margin-top: 0

  dl
    display: grid
    grid-template-columns: 8.5em minmax(0, 1fr)
    gap: var(--sp-1) var(--sp-3)
    margin: 0
    font-size: var(--fs-sm)

  dt
    display: flex
    flex-wrap: wrap
    align-items: flex-start
    gap: var(--sp-1)

  dd
    margin: 0

  kbd
    min-width: 1.6em
    padding: 0 var(--sp-1)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    font-family: inherit
    font-size: var(--fs-xs)
    line-height: 1.6
    text-align: center
</style>
