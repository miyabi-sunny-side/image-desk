<script lang="ts">
  // The gachas and the edits side by side at the head of the form, the one shown pressed in:
  // the pictures beside the form stay as they are (DESIGN.md, ガチャと加工).
  import { go, router } from "./router.svelte";

  const DESKS = [
    { screen: "gacha", label: "ガチャ", href: "/" },
    { screen: "edit", label: "加工", href: "/edit" },
  ] as const;
</script>

<nav class="desk-tabs" aria-label="ガチャと加工">
  {#each DESKS as desk (desk.screen)}
    <a
      href={desk.href}
      aria-current={router.screen === desk.screen ? "page" : undefined}
      onclick={(event) => {
        event.preventDefault();
        go(desk.screen);
      }}>{desk.label}</a
    >
  {/each}
</nav>

<style lang="sass">
  // where the label of the model stood, as near to the field as a label is
  .desk-tabs
    display: flex
    margin-bottom: calc(var(--sp-1) - var(--sp-3))
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    overflow: hidden

  a
    display: inline-flex
    flex: 1
    align-items: center
    justify-content: center
    min-height: 32px
    color: var(--c-muted)
    font-size: var(--fs-sm)
    text-decoration: none

    & + a
      border-left: 1px solid var(--c-border)

    &[aria-current="page"]
      background: var(--c-accent-subtle)
      color: var(--c-on-surface)
      font-weight: 600
</style>
