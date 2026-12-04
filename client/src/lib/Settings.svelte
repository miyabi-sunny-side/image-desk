<script lang="ts">
  // The settings: a column of sections, one for each thing set (DESIGN.md, 設定の画面).
  import CivitaiSection from "./CivitaiSection.svelte";
  import DictionarySection from "./DictionarySection.svelte";
  import { dictionary } from "./dictionary.svelte";
  import HoldSection from "./HoldSection.svelte";
  import OverridesSection from "./OverridesSection.svelte";

  let title = $state<HTMLElement | undefined>();

  // the keys come to the screen opened, and what the dictionary is is read anew
  $effect(() => {
    title?.focus({ preventScroll: true });
    void dictionary.load();
  });
</script>

<div class="settings" data-screen="settings">
  <h1 tabindex="-1" bind:this={title}>設定</h1>
  <DictionarySection />
  <OverridesSection />
  <CivitaiSection />
  <HoldSection />
</div>

<style lang="sass">
  .settings
    display: flex
    flex-direction: column
    gap: var(--sp-5)
    max-width: 720px
    margin: 0 auto

  h1
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

    &:focus
      outline: none
</style>
