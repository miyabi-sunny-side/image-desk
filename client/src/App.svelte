<script lang="ts">
  import Header from "./lib/Header.svelte";
  import ModelPicker from "./lib/ModelPicker.svelte";
  import { desk, loadDesk } from "./lib/desk.svelte";

  $effect(() => {
    void loadDesk();
  });
</script>

<svelte:head>
  <title>image-desk</title>
</svelte:head>

<Header />

<main class="content" data-state={desk.state}>
  {#if desk.state === "loading"}
    <p class="state">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if desk.state === "error"}
    <div class="state-wrap">
      <p class="state error">読み込みに失敗しました</p>
      <button class="btn" type="button" onclick={() => void loadDesk()}>
        再試行
      </button>
    </div>
  {:else}
    <ModelPicker />
  {/if}
</main>
