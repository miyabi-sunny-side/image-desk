<script lang="ts">
  // The LoRAs: one installed from an address or a number of Civitai, fetched in the background
  // while the page goes on; each listed with where its fetch is, changed, stopped, taken up again
  // or removed with its file (DESIGN.md, LoRAの画面).
  import { tick } from "svelte";

  import { Refused, type Lora } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import Icon from "./Icon.svelte";
  import LoraEditor from "./LoraEditor.svelte";
  import { loras } from "./loras.svelte";
  import { FAMILIES, familyLabel } from "./models.svelte";

  let title = $state<HTMLElement | undefined>();
  let source = $state("");
  let version = $state("");
  let name = $state("");
  let adding = $state(false);
  let failed = $state<string | null>(null);
  /** The family the list is narrowed to: "" for all, "none" for those undecided. */
  let family = $state("");
  let editing = $state<Lora | null>(null);
  let removing = $state<Lora | null>(null);
  let acting = $state<string | null>(null);

  // the keys come to the screen opened, and the LoRAs are read anew
  $effect(() => {
    title?.focus({ preventScroll: true });
    void loras.load();
  });

  const shown = $derived(
    loras.list.filter((lora) =>
      family === ""
        ? true
        : family === "none"
          ? lora.family === null
          : lora.family === family,
    ),
  );

  async function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (adding || source.trim() === "") {
      return;
    }
    adding = true;
    failed = null;
    try {
      const asked: { source: string; version?: number; name?: string } = {
        source: source.trim(),
      };
      if (version.trim() !== "") {
        asked.version = Number(version.trim());
      }
      if (name.trim() !== "") {
        asked.name = name.trim();
      }
      await loras.add(asked);
      source = "";
      version = "";
      name = "";
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    } finally {
      adding = false;
    }
  }

  /** Does `what` to a LoRA, telling what was refused. */
  async function act(what: () => Promise<unknown>) {
    acting = null;
    try {
      await what();
    } catch (error) {
      acting =
        error instanceof Refused || error instanceof Error
          ? error.message
          : String(error);
    }
  }

  /** Puts the keys on `target`, unless a dialog opened meanwhile holds them. */
  function settle(target: HTMLElement | null) {
    if (document.querySelector('[aria-modal="true"]') === null) {
      target?.focus();
    }
  }

  /** The button that changes the LoRA `id`. */
  function editOf(id: number): HTMLElement | null {
    return document.querySelector<HTMLElement>(
      `[data-lora="${id}"] [data-edit]`,
    );
  }

  async function remove(lora: Lora) {
    removing = null;
    const index = shown.findIndex((one) => one.id === lora.id);
    await act(() => loras.remove(lora.id));
    await tick();
    const next = shown[Math.min(index, shown.length - 1)];
    settle(
      next === undefined
        ? document.getElementById("lora-source")
        : editOf(next.id),
    );
  }

  async function edited(lora: Lora) {
    editing = null;
    await tick();
    settle(editOf(lora.id));
  }

  /** How big `bytes` is, in the unit people read it in. */
  function megabytes(bytes: number): string {
    const value = bytes / 1_000_000;
    return `${value < 10 ? value.toFixed(1) : Math.round(value)} MB`;
  }

  /** Where the fetch of `lora` is, in words. */
  function where(lora: Lora): string {
    switch (lora.state) {
      case "waiting":
        return "取得待ち";
      case "fetching": {
        const progress = lora.progress;
        if (progress === null || progress.total <= 0) {
          return "取得中";
        }
        const share = Math.round((progress.done / progress.total) * 100);
        return `取得中 ${share}%（${megabytes(progress.done)} / ${megabytes(progress.total)}）`;
      }
      case "ready":
        return "導入済み";
      case "failed":
        return `失敗: ${lora.error ?? "理由は分かりません"}`;
      case "stopped":
        return "中止（再開できます）";
    }
  }

  function share(lora: Lora): number {
    const progress = lora.progress;
    return progress === null || progress.total <= 0
      ? 0
      : Math.min(progress.done / progress.total, 1);
  }
</script>

<div class="loras-screen" data-screen="loras">
  <h1 tabindex="-1" bind:this={title}>LoRA</h1>

  <form class="install" {onsubmit}>
    <label class="label" for="lora-source">CivitaiのURLかモデルID</label>
    <div class="row">
      <input
        id="lora-source"
        type="text"
        autocomplete="off"
        spellcheck="false"
        disabled={!loras.installs}
        bind:value={source}
        aria-invalid={failed === null ? undefined : "true"}
        aria-describedby={failed === null ? undefined : "lora-install-error"}
      />
      <button
        class="btn"
        type="submit"
        disabled={!loras.installs || source.trim() === "" || adding}
        aria-busy={adding}
      >
        {#if adding}<span class="spinner" aria-hidden="true"></span>{/if}導入
      </button>
    </div>
    <details>
      <summary>バージョンと名前</summary>
      <div class="more">
        <div class="field">
          <label class="label" for="lora-version"
            >バージョンのID（省くと最新）</label
          >
          <input
            id="lora-version"
            type="text"
            inputmode="numeric"
            autocomplete="off"
            disabled={!loras.installs}
            bind:value={version}
          />
        </div>
        <div class="field">
          <label class="label" for="lora-name">名前（省くと題から）</label>
          <input
            id="lora-name"
            type="text"
            autocomplete="off"
            spellcheck="false"
            disabled={!loras.installs}
            bind:value={name}
          />
        </div>
      </div>
    </details>
    {#if !loras.installs}
      <p class="muted" role="status">
        ComfyUIのモデルの置き場（comfyui_models）が設定されていないため、導入できません。
      </p>
    {/if}
    {#if failed !== null}
      <p class="error" id="lora-install-error" role="alert">
        導入できませんでした: {failed}
      </p>
    {/if}
  </form>

  <div class="filter">
    <label class="label" for="lora-family">系統</label>
    <select id="lora-family" bind:value={family}>
      <option value="">すべて</option>
      {#each FAMILIES as [id, label] (id)}
        <option value={id}>{label}</option>
      {/each}
      <option value="none">系統が未定</option>
    </select>
  </div>

  {#if acting !== null}
    <p class="error" role="alert">できませんでした: {acting}</p>
  {/if}

  {#if loras.state === "loading"}
    <p class="muted">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if loras.state === "error"}
    <p class="muted">
      読み込めませんでした
      <button class="btn" type="button" onclick={() => void loras.load()}
        >再試行</button
      >
    </p>
  {:else if shown.length === 0}
    <p class="muted">
      {loras.list.length === 0
        ? "LoRAはまだありません。CivitaiのURLかモデルIDから導入できます"
        : "この系統のLoRAはありません"}
    </p>
  {:else}
    <ul class="list">
      {#each shown as lora (lora.id)}
        <li data-lora={lora.id} data-state={lora.state}>
          <span class="preview">
            {#if lora.preview !== null}
              <img src={lora.preview.url} alt="" loading="lazy" />
            {:else}
              <span class="none">画像なし</span>
            {/if}
          </span>
          <div class="text">
            <p class="name">
              {lora.name}<span class="title">{lora.title}</span>
            </p>
            <p class="meta">
              {#if lora.family === null}
                <span class="undecided"
                  ><Icon
                    name="triangle-alert"
                  />系統が未定（選ぶまで使えません）</span
                >
              {:else}
                {familyLabel(lora.family)}
              {/if}・強度 {lora.strength}
            </p>
            {#if lora.trained_words.length > 0}
              <p class="words">{lora.trained_words.join(", ")}</p>
            {/if}
            <p
              class="where"
              class:error={lora.state === "failed"}
              role={lora.state === "fetching" ? "status" : undefined}
            >
              {where(lora)}
            </p>
            {#if lora.state === "fetching"}
              <div class="bar" aria-hidden="true">
                <div
                  class="done"
                  style:width="{Math.round(share(lora) * 100)}%"
                ></div>
              </div>
            {/if}
          </div>
          <div class="actions">
            <button
              class="icon-btn"
              type="button"
              aria-label="「{lora.name}」の取得を中止"
              title="取得を中止"
              disabled={lora.state !== "waiting" && lora.state !== "fetching"}
              onclick={() => void act(() => loras.cancel(lora.id))}
            >
              <Icon name="ban" />
            </button>
            <button
              class="icon-btn"
              type="button"
              aria-label="「{lora.name}」の取得を再開"
              title="取得を再開"
              disabled={lora.state !== "failed" && lora.state !== "stopped"}
              onclick={() => void act(() => loras.refetch(lora.id))}
            >
              <Icon name="refresh-cw" />
            </button>
            <button
              class="icon-btn"
              type="button"
              data-edit
              aria-label="「{lora.name}」を変える"
              title="変える"
              onclick={() => (editing = lora)}
            >
              <Icon name="pencil" />
            </button>
            <button
              class="icon-btn"
              type="button"
              data-remove
              aria-label="「{lora.name}」を消す"
              title="消す"
              onclick={() => (removing = lora)}
            >
              <Icon name="trash" />
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

{#if editing !== null}
  {@const lora = editing}
  <LoraEditor
    {lora}
    onclose={() => {
      // read before the dialog goes, with what it holds
      const id = lora.id;
      editing = null;
      void tick().then(() => settle(editOf(id)));
    }}
    onsaved={edited}
  />
{/if}

{#if removing !== null}
  {@const lora = removing}
  <ConfirmModal
    title="LoRAを消す"
    message={`「${lora.name}」を消します。ComfyUIのモデルの置き場にあるファイルも消えます。`}
    action="消す"
    onconfirm={() => void remove(lora)}
    onclose={() => {
      const id = lora.id;
      removing = null;
      void tick().then(() =>
        settle(
          document.querySelector<HTMLElement>(
            `[data-lora="${id}"] [data-remove]`,
          ),
        ),
      );
    }}
  />
{/if}

<style lang="sass">
  .loras-screen
    display: flex
    flex-direction: column
    gap: var(--sp-4)
    width: 100%
    max-width: 720px
    margin: 0 auto

  h1
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

    &:focus
      outline: none

  p
    margin: 0

  .label
    font-size: var(--fs-md)
    font-weight: 500

  .install
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .row
    display: flex
    gap: var(--sp-2)

  input, select
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit

    &:disabled
      opacity: 0.5

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  .row input
    flex: 1
    min-width: 0

  .row .btn
    flex-shrink: 0

  details
    font-size: var(--fs-sm)

  summary
    color: var(--c-muted)
    cursor: pointer

  .more
    display: flex
    flex-wrap: wrap
    gap: var(--sp-3)
    margin-top: var(--sp-2)

  .field
    display: flex
    flex: 1 1 200px
    flex-direction: column
    gap: var(--sp-1)

  .filter
    display: flex
    align-items: center
    gap: var(--sp-2)

  .muted
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

  li
    display: flex
    align-items: flex-start
    gap: var(--sp-3)
    padding: var(--sp-3) 0
    border-bottom: 1px solid var(--c-border)

    @media (max-width: 767px)
      flex-wrap: wrap

  // what the server chose to show of it, else a square that says so
  .preview
    display: flex
    flex-shrink: 0
    align-items: center
    justify-content: center
    width: 64px
    height: 64px
    overflow: hidden
    border-radius: var(--radius-sm)
    background: var(--c-wash-base)

    img
      width: 100%
      height: 100%
      object-fit: cover

  .none
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .text
    display: flex
    flex: 1
    flex-direction: column
    gap: 2px
    min-width: 0

  .name
    overflow-wrap: anywhere
    font-weight: 600

  .title
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 400

  .meta, .words, .where
    overflow-wrap: anywhere
    font-size: var(--fs-sm)

  .meta, .words
    color: var(--c-muted)

  .undecided
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    color: var(--c-on-surface)

    :global(.icon)
      width: 16px
      height: 16px
      color: var(--c-accent)

  // how much of it came (DESIGN.md, 進み具合)
  .bar
    height: 8px
    margin-top: var(--sp-1)
    border-radius: var(--radius-sm)
    background: var(--c-border)
    overflow: hidden

    .done
      height: 100%
      background: var(--c-accent)

  .actions
    display: flex
    flex-shrink: 0

    @media (max-width: 767px)
      width: 100%
      justify-content: flex-end

    .icon-btn:disabled
      opacity: 0.5
      cursor: default
</style>
