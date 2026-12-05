<script lang="ts">
  // The key of Civitai, for the LoRAs it lets only a signed-in user download: kept or let go,
  // and told only whether it is kept, never what it is.
  import { tick } from "svelte";

  import { deleteCivitaiKey, fetchCivitai, putCivitaiKey } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";

  let kept = $state<boolean | null>(null);
  let key = $state("");
  let saving = $state(false);
  let failed = $state<string | null>(null);
  let removing = $state(false);

  async function load() {
    try {
      kept = (await fetchCivitai()).key;
    } catch {
      kept = null;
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

<section class="civitai" aria-labelledby="civitai-title">
  <h2 id="civitai-title">CivitaiのAPIキー</h2>
  <p class="state" role="status">
    {kept === null ? "読み込めませんでした" : kept ? "登録済み" : "未登録"}
  </p>
  <form {onsubmit}>
    <label class="label" for="civitai-key">{kept ? "新しいキー" : "キー"}</label
    >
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
      <button
        class="btn"
        type="button"
        disabled={kept !== true}
        onclick={() => (removing = true)}
      >
        削除
      </button>
    </div>
  </form>
  {#if failed !== null}
    <p class="error" role="alert">できませんでした: {failed}</p>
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
  .civitai
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  h2
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

  p
    margin: 0

  .state
    font-size: var(--fs-sm)

  form
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500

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

  .btn:disabled
    opacity: 0.5
    cursor: default

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
