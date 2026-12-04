<script lang="ts">
  import {
    chooseModel,
    drawsGachas,
    groups,
    loadModels,
    models,
    watchComfyui,
  } from "./models.svelte";

  $effect(() => {
    void loadModels();
  });

  // a ComfyUI that comes back is told without a retry
  $effect(() => {
    if (models.comfyuiError !== null) {
      return watchComfyui();
    }
  });

  // the models of the gachas: those that edit pictures are chosen on the edits
  const gachaModels = $derived(models.list.filter(drawsGachas));
  const grouped = $derived(groups(gachaModels));
  const lacking = $derived(gachaModels.filter((model) => !model.available));
</script>

<section class="models" data-state={models.state}>
  {#if models.state === "loading"}
    <p class="state">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if models.state === "error"}
    <div class="state-wrap">
      <p class="state error">モデルの一覧を読み込めませんでした</p>
      <button class="btn" type="button" onclick={() => void loadModels()}>
        再試行
      </button>
    </div>
  {:else}
    <label class="field">
      <!-- the tabs of the desks stand where the label stood: the name stays for what reads it -->
      <span class="label hidden">モデル</span>
      <select
        value={models.chosen ?? ""}
        onchange={(event) => chooseModel(event.currentTarget.value)}
      >
        {#if models.chosen === null}
          <option value="" disabled>使えるモデルがありません</option>
        {/if}
        {#each grouped as group (group.family)}
          <optgroup label={group.label}>
            {#each group.models as model (model.id)}
              <option value={model.id} disabled={!model.available}>
                {model.name}{model.available ? "" : "（未導入）"}
              </option>
            {/each}
          </optgroup>
        {/each}
      </select>
    </label>
    {#if models.comfyuiError !== null}
      <div class="problem">
        <p class="error">ComfyUI に接続できません</p>
        <button class="btn" type="button" onclick={() => void loadModels()}>
          再試行
        </button>
      </div>
      <details>
        <summary>詳細</summary>
        <p class="cause">{models.comfyuiError}</p>
      </details>
    {:else if lacking.length > 0}
      <details>
        <summary>未導入 {lacking.length}</summary>
        <ul>
          {#each lacking as model (model.id)}
            <li>
              {model.name}
              <ul>
                {#each model.missing as path (path)}
                  <li><code>{path}</code></li>
                {/each}
              </ul>
            </li>
          {/each}
        </ul>
      </details>
    {/if}
  {/if}
</section>

<style lang="sass">
  .hidden
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap

  .models
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  select
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit

  .problem
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2) var(--sp-3)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  details
    font-size: var(--fs-sm)
    color: var(--c-muted)

  summary
    cursor: pointer

  ul
    margin: var(--sp-1) 0 0
    padding-left: var(--sp-5)

  .cause, code
    overflow-wrap: anywhere

  .cause
    margin: var(--sp-1) 0 0

  code
    font-size: var(--fs-xs)
</style>
