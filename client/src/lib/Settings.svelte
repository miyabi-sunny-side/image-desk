<script lang="ts">
  // The settings: a column of sections, one for each thing set, and after them what helps
  // with the page (the prompts written before, the keys), which its keys open too.
  import CivitaiSection from "./CivitaiSection.svelte";
  import DictionarySection from "./DictionarySection.svelte";
  import { dictionary } from "./dictionary.svelte";
  import HoldSection from "./HoldSection.svelte";
  import OverridesSection from "./OverridesSection.svelte";

  let {
    onhistory,
    onkeys,
  }: {
    /** Opens the history of the prompts. */
    onhistory?: () => void;
    /** Opens the list of the keys. */
    onkeys?: () => void;
  } = $props();

  let title = $state<HTMLElement | undefined>();

  // the keys come to the screen opened, and what the dictionary is is read anew
  $effect(() => {
    title?.focus({ preventScroll: true });
    void dictionary.load();
  });
</script>

<div class="screen settings" data-screen="settings">
  <div class="screen-bar">
    <h1 tabindex="-1" bind:this={title}>設定</h1>
  </div>
  <DictionarySection />
  <OverridesSection />
  <CivitaiSection />
  <HoldSection />
  <section class="card section" aria-labelledby="aids-title">
    <h2 id="aids-title">補助</h2>
    <ul class="lines aids">
      <li>
        <button class="btn" type="button" data-open-history onclick={onhistory}
          >プロンプト履歴</button
        >
        <span class="about"
          >これまでに送ったプロンプトを探して、入力欄へ戻します<kbd>Ctrl+R</kbd
          ></span
        >
      </li>
      <li>
        <button class="btn" type="button" data-open-keys onclick={onkeys}
          >キー操作</button
        >
        <span class="about">キーボードでできる操作の一覧です<kbd>?</kbd></span>
      </li>
    </ul>
  </section>
</div>

<style lang="sass">
  // what opens each, as wide as the other, then what it is; under it where the window is narrow
  .aids > li
    flex-wrap: wrap
    gap: var(--sp-2) var(--sp-3)

  .btn
    flex-shrink: 0
    min-width: 9em

  .about
    flex: 1 1 200px
    color: var(--c-muted)
    font-size: var(--fs-sm)

  kbd
    margin-left: var(--sp-2)
    padding: 0 var(--sp-1)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    font: inherit
    font-size: var(--fs-xs)
</style>
