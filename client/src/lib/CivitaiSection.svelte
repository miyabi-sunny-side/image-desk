<script lang="ts">
  // The key of Civitai, for the LoRAs it lets only a signed-in user download: kept or let go,
  // and told only whether it is kept, never what it is.
  import { tick } from "svelte";

  import { deleteCivitaiKey, fetchCivitai, putCivitaiKey } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";

  let reading = $state<"loading" | "ready" | "error">("loading");
  let kept = $state(false);
  let key = $state("");
  let saving = $state(false);
  let failed = $state<string | null>(null);
  let removing = $state(false);

  async function load() {
    reading = "loading";
    try {
      kept = (await fetchCivitai()).key;
      reading = "ready";
    } catch {
      reading = "error";
    }
  }

  $effect(() => {
    void load();
  });

  async function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving || key.trim() === "") {
      return;
    }
    saving = true;
    failed = null;
    try {
      await putCivitaiKey(key.trim());
      key = "";
      await load();
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    } finally {
      saving = false;
    }
  }

  async function remove() {
    removing = false;
    failed = null;
    try {
      await deleteCivitaiKey();
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
    await load();
    await tick();
    document.getElementById("civitai-key")?.focus();
  }
</script>

<section class="card section" aria-labelledby="civitai-title">
  <div class="card-head">
    <h2 id="civitai-title">CivitaiのAPIキー</h2>
    {#if reading === "loading"}
      <p class="msg" role="status">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if reading === "error"}
      <p class="msg error" role="alert">
        読み込めませんでした
        <button class="btn compact" type="button" onclick={() => void load()}>
          再試行
        </button>
      </p>
    {:else}
      <p class="msg" role="status">{kept ? "登録済み" : "未登録"}</p>
    {/if}
  </div>
  <form {onsubmit}>
    <label class="label" for="civitai-key"
      >{reading === "ready" && kept ? "新しいキー" : "キー"}</label
    >
    <!-- the key kept is let go of only while there is one -->
    <div class="row">
      <input
        id="civitai-key"
        type="password"
        autocomplete="off"
        spellcheck="false"
        bind:value={key}
      />
      <button
        class="btn"
        type="submit"
        disabled={key.trim() === "" || saving}
        aria-busy={saving}
      >
        {#if saving}<span class="spinner" aria-hidden="true"></span>{/if}登録
      </button>
      {#if reading === "ready" && kept}
        <button
          class="btn danger"
          type="button"
          onclick={() => (removing = true)}
        >
          削除
        </button>
      {/if}
    </div>
  </form>
  {#if failed !== null}
    <p class="msg error" role="alert">できませんでした: {failed}</p>
  {/if}
</section>

{#if removing}
  <ConfirmModal
    title="APIキーを削除"
    message="登録したCivitaiのAPIキーを削除します。ログインが要るLoRAは取得できなくなります。"
    action="削除"
    onconfirm={() => void remove()}
    onclose={() => {
      removing = false;
      document.getElementById("civitai-key")?.focus();
    }}
  />
{/if}

<style lang="sass">
  form
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .row
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)

  input
    flex: 1 1 200px
    min-width: 0
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit
</style>
