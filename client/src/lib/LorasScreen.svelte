<script lang="ts">
  // The LoRAs: one installed from an address or a number of Civitai, fetched in the background
  // while the page goes on; each listed with where its fetch is, changed, stopped, taken up again
  // or removed with its file.
  import { tick } from "svelte";

  import { Refused, type Lora } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import Icon from "./Icon.svelte";
  import LoraEditor from "./LoraEditor.svelte";
  import LoraSearch from "./LoraSearch.svelte";
  import { loras, megabytes } from "./loras.svelte";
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

  /** Stops the fetch of a LoRA or takes it up again; the button that did it gone, the keys go on
   * to the one in its place, else to what changes the LoRA. */
  async function fetchOf(id: number, what: () => Promise<unknown>) {
    await act(what);
    await tick();
    settle(
      document.querySelector<HTMLElement>(`[data-lora="${id}"] [data-fetch]`) ??
        editOf(id),
    );
  }

  /** The button that changes the LoRA `id`. */
  function editOf(id: number): HTMLElement | null {
    return document.querySelector<HTMLElement>(
      `[data-lora="${id}"] [data-edit]`,
    );
  }

  /** Visible focus target when the last LoRA row is removed, avoiding closed `<details>` inputs. */
  function emptyFallbackFocus(): HTMLElement | null {
    const search = document.getElementById(
      "lora-search-q",
    ) as HTMLInputElement | null;
    if (search !== null && !search.disabled) {
      return search;
    }
    return document.getElementById("lora-family") ?? title ?? null;
  }

  async function remove(lora: Lora) {
    removing = null;
    const index = shown.findIndex((one) => one.id === lora.id);
    await act(() => loras.remove(lora.id));
    await tick();
    const next = shown[Math.min(index, shown.length - 1)];
    settle(next === undefined ? emptyFallbackFocus() : editOf(next.id));
  }

  async function edited(lora: Lora) {
    editing = null;
    await tick();
    settle(editOf(lora.id));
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

<div class="screen loras-screen" data-screen="loras">
  <div class="screen-bar">
    <h1 tabindex="-1" bind:this={title}>LoRA</h1>
  </div>

  <section class="card section install" aria-labelledby="install-title">
    <h2 id="install-title">導入</h2>
    <LoraSearch />
    <details class="fold fallback">
      <summary>URL / ID から導入</summary>
      <form class="fallback-form" {onsubmit}>
        <div class="field">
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
              aria-describedby={failed === null
                ? undefined
                : "lora-install-error"}
            />
            <button
              class="btn accent"
              type="submit"
              disabled={!loras.installs || source.trim() === "" || adding}
              aria-busy={adding}
            >
              {#if adding}<span class="spinner" aria-hidden="true"
                ></span>{/if}導入
            </button>
          </div>
        </div>
        <details class="fold">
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
        {#if failed !== null}
          <p class="msg error" id="lora-install-error" role="alert">
            導入できませんでした: {failed}
          </p>
        {/if}
      </form>
    </details>
    {#if !loras.installs}
      <p class="msg" role="status">
        ComfyUIのモデルの置き場（comfyui_models）が設定されていないため、導入できません。
      </p>
    {/if}
  </section>

  <section class="card section" aria-labelledby="loras-title">
    <div class="card-head">
      <h2 id="loras-title">導入したLoRA</h2>
      <div class="filter">
        <label class="label" for="lora-family">系統</label>
        <select id="lora-family" class="compact" bind:value={family}>
          <option value="">すべて</option>
          {#each FAMILIES as [id, label] (id)}
            <option value={id}>{label}</option>
          {/each}
          <option value="none">系統が未定</option>
        </select>
      </div>
    </div>

    {#if acting !== null}
      <p class="msg error" role="alert">できませんでした: {acting}</p>
    {/if}

    {#if loras.state === "loading"}
      <p class="msg">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if loras.state === "error"}
      <p class="msg error" role="alert">
        読み込めませんでした
        <button
          class="btn compact"
          type="button"
          onclick={() => void loras.load()}>再試行</button
        >
      </p>
    {:else if shown.length === 0}
      <p class="msg">
        {loras.list.length === 0
          ? "LoRAはまだありません。上の検索やURL・IDから導入できます"
          : "この系統のLoRAはありません"}
      </p>
    {:else}
      <ul class="lines">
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
                {lora.name}<span class="reading">{lora.title}</span>
              </p>
              <p class="meta">
                {#if lora.family === null}
                  <span class="undecided"
                    ><Icon
                      name="triangle-alert"
                    />系統が未定（選ぶまで使えません）</span
                  >
                {:else}
                  <span>{familyLabel(lora.family)}</span>
                {/if}
                <span>強度 {lora.strength}</span>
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
                <div class="meter" aria-hidden="true">
                  <div
                    class="done"
                    style:width="{Math.round(share(lora) * 100)}%"
                  ></div>
                </div>
              {/if}
            </div>
            <!-- one place for what its fetch can be asked next: stopped while it goes on,
                 taken up again once it stopped or failed, nothing once it is here -->
            <div class="actions">
              {#if lora.state === "waiting" || lora.state === "fetching"}
                <button
                  class="icon-btn danger"
                  type="button"
                  data-fetch
                  aria-label="「{lora.name}」の取得を中止"
                  title="取得を中止"
                  onclick={() =>
                    void fetchOf(lora.id, () => loras.cancel(lora.id))}
                >
                  <Icon name="ban" />
                </button>
              {:else if lora.state === "failed" || lora.state === "stopped"}
                <button
                  class="icon-btn"
                  type="button"
                  data-fetch
                  aria-label="「{lora.name}」の取得を再開"
                  title="取得を再開"
                  onclick={() =>
                    void fetchOf(lora.id, () => loras.refetch(lora.id))}
                >
                  <Icon name="refresh-cw" />
                </button>
              {/if}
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
                class="icon-btn danger"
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
  </section>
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
  .fallback-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    margin-top: var(--sp-2)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    min-width: 0

  .row
    display: flex
    gap: var(--sp-2)

    input
      flex: 1
      min-width: 0

    // as high as the field it sends
    .btn
      flex-shrink: 0
      min-height: 44px

  input
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:focus-visible
      border-color: var(--c-accent)

    &:disabled
      opacity: 0.5

    &[aria-invalid="true"]
      border-color: var(--c-danger)

  .more
    display: flex
    flex-wrap: wrap
    gap: var(--sp-3)

    .field
      flex: 1 1 200px

  .filter
    display: flex
    align-items: center
    gap: var(--sp-2)

  // the picture of a row at its top, beside all that is told of it
  .lines > li
    align-items: flex-start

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

  p
    margin: 0

  .words, .where
    overflow-wrap: anywhere
    font-size: var(--fs-sm)

  .words
    color: var(--c-muted)

  .error
    color: var(--c-danger)

  .undecided
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    color: var(--c-on-surface)

    :global(.icon)
      width: 16px
      height: 16px
      color: var(--c-accent-text)

  .meter
    margin-top: var(--sp-1)

  // a narrow window: what is done with a row under what is told of it, in every row
  @media (max-width: 767px)
    .lines > li
      flex-wrap: wrap

    .actions
      width: 100%
      justify-content: flex-end
</style>
