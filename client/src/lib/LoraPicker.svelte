<script lang="ts">
  // LoRA picker modal: search and filter installed LoRAs by family, toggling multiple LoRAs
  // into the prompt without closing the modal.
  import type { Lora } from "./api";
  import { loras } from "./loras.svelte";
  import Modal from "./Modal.svelte";
  import { familyLabel } from "./models.svelte";
  import { matchesQuery } from "./presets";
  import { parseLoras } from "./prompting";
  import { go } from "./router.svelte";
  import Segments from "./Segments.svelte";

  type Scope = "family" | "all";

  let {
    prompt,
    family = null,
    onadd,
    onremove,
    onclose,
  }: {
    prompt: string;
    family?: string | null;
    onadd: (lora: Lora) => void;
    onremove: (lora: Lora) => void;
    onclose: () => void;
  } = $props();

  let scope = $state<Scope>("family");
  let query = $state("");

  const SCOPES: readonly { value: Scope; label: string }[] = [
    { value: "family", label: "この系統のみ" },
    { value: "all", label: "すべて" },
  ];

  const appliedNames = $derived(
    new Set(parseLoras(prompt).map((one) => one.name.toLowerCase())),
  );

  const visible = $derived(
    loras.list.filter((lora) => {
      if (scope === "family" && family !== null && lora.family !== family) {
        return false;
      }
      return matchesQuery(query, [
        lora.name,
        lora.title,
        ...lora.trained_words,
      ]);
    }),
  );

  function unusableReason(lora: Lora): string | null {
    if (lora.state !== "ready") {
      return "未取得";
    }
    if (lora.family === null) {
      return "系統が未定";
    }
    if (family !== null && lora.family !== family) {
      return "別の系統";
    }
    return null;
  }

  function openLorasScreen() {
    onclose();
    go("loras");
  }
</script>

<Modal title="LoRA を選ぶ" size="wide" {onclose}>
  {#snippet footer()}
    <button class="btn" type="button" onclick={openLorasScreen}>
      LoRA 画面で導入する
    </button>
    <button class="btn primary" type="button" onclick={onclose}>完了</button>
  {/snippet}

  <div class="picker">
    <div class="controls">
      <div class="search-row">
        <label class="sr-only" for="lora-search">LoRA を検索</label>
        <input
          id="lora-search"
          type="search"
          placeholder="名前・タイトル・トリガーワードで検索"
          autocomplete="off"
          data-autofocus
          bind:value={query}
        />
      </div>
      <div class="scope-row">
        <Segments
          kind="tabs"
          label="表示する LoRA"
          options={SCOPES}
          value={scope}
          onchoose={(value) => (scope = value)}
        />
      </div>
    </div>

    {#if loras.list.length === 0}
      <div class="empty">
        <p class="state">導入済みの LoRA はまだありません。</p>
        <div class="empty-actions">
          <button class="btn" type="button" onclick={openLorasScreen}>
            LoRA 画面で導入する
          </button>
        </div>
      </div>
    {:else if visible.length === 0 && query.trim() === ""}
      <div class="empty">
        <p class="state">この系統の LoRA はまだありません。</p>
        <div class="empty-actions">
          <button class="btn" type="button" onclick={openLorasScreen}>
            LoRA 画面で導入する
          </button>
        </div>
      </div>
    {:else if visible.length === 0}
      <p class="state">一致する LoRA はありません</p>
    {:else}
      <ul class="list">
        {#each visible as lora (lora.id)}
          {@const applied = appliedNames.has(lora.name.toLowerCase())}
          {@const reason = unusableReason(lora)}
          <li class="row" data-picker-lora={lora.name}>
            {#if lora.preview !== null}
              <img class="thumb" src={lora.preview.url} alt="" loading="lazy" />
            {:else}
              <span class="thumb none" aria-hidden="true"></span>
            {/if}
            <div class="info">
              <p class="head">
                <span class="name">{lora.name}</span>
                <span class="badge">
                  {lora.family === null ? "系統未定" : familyLabel(lora.family)}
                </span>
                <span class="strength">強度 {lora.strength}</span>
              </p>
              {#if lora.title !== "" && lora.title !== lora.name}
                <p class="title">{lora.title}</p>
              {/if}
              {#if lora.trained_words.length > 0}
                <p class="triggers">{lora.trained_words.join(", ")}</p>
              {/if}
              {#if !applied && reason !== null}
                <p class="reason">{reason}</p>
              {/if}
            </div>
            <button
              class="btn compact toggle"
              type="button"
              aria-pressed={applied}
              disabled={!applied && reason !== null}
              onclick={() => (applied ? onremove(lora) : onadd(lora))}
            >
              {applied ? "解除" : "追加"}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</Modal>

<style lang="sass">
  .picker
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .controls
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .search-row
    display: flex

    input
      width: 100%
      min-height: 44px
      padding: var(--sp-2) var(--sp-3)
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-sm)
      background: var(--c-input)
      color: var(--c-on-surface)
      font: inherit

      &:focus-visible
        border-color: var(--c-accent)

  .sr-only
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap

  .scope-row
    display: flex

  .state
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .empty
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    padding: var(--sp-3) 0

  .empty-actions
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

  .row
    display: flex
    align-items: center
    gap: var(--sp-3)
    padding: var(--sp-2) 0
    border-bottom: 1px solid var(--c-border-subtle)

  .thumb
    flex-shrink: 0
    width: 48px
    height: 48px
    object-fit: cover
    border-radius: var(--radius-sm)

  .none
    background: var(--c-wash-base)

  .info
    flex: 1
    min-width: 0
    display: flex
    flex-direction: column
    gap: 2px

  .head
    display: flex
    flex-wrap: wrap
    align-items: baseline
    gap: var(--sp-2)
    margin: 0

  .name
    font-weight: 600
    overflow-wrap: anywhere

  .badge
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .strength
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .title
    margin: 0
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  .triggers
    display: -webkit-box
    margin: 0
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .reason
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-xs)

  .toggle
    flex-shrink: 0
    min-width: 64px

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-text)
      font-weight: 600
</style>
