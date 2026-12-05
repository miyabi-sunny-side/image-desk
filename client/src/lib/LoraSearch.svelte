<script lang="ts">
  // Search Civitai / Civitai.red LoRAs via the desk proxy and queue installations directly.
  import {
    Refused,
    searchLoras,
    type LoraSearchModel,
    type LoraSearchVersion,
    type LoraState,
  } from "./api";
  import { loras, megabytes } from "./loras.svelte";
  import { familyLabel } from "./models.svelte";
  import { go } from "./router.svelte";

  const BASE_MODELS = [
    "Illustrious",
    "NoobAI",
    "SDXL 1.0",
    "Pony",
    "Anima",
  ] as const;

  const SORTS = [
    ["Most Downloaded", "人気順"],
    ["Highest Rated", "高評価順"],
    ["Newest", "新着順"],
  ] as const;

  let site = $state("civitai.com");
  let query = $state("");
  let baseModel = $state("");
  let sort = $state("Most Downloaded");

  interface SearchSnapshot {
    site: string;
    q: string;
    base_model: string;
    sort: string;
  }

  let items = $state<LoraSearchModel[]>([]);
  let nextCursor = $state<string | null>(null);
  let activeSnapshot = $state<SearchSnapshot | null>(null);
  let searched = $state(false);
  let searching = $state(false);
  let loadingMore = $state(false);
  let error = $state<string | null>(null);
  let needsKey = $state(false);
  let installError = $state<string | null>(null);

  let activeController: AbortController | null = null;
  let searchGeneration = 0;

  /** Selected version_id per model_id. */
  let chosen = $state<Record<number, number>>({});
  /** In-flight install requests keyed by version_id. */
  let installing = $state<Record<number, boolean>>({});

  $effect(() => {
    return () => {
      activeController?.abort();
      activeController = null;
    };
  });

  function currentVersion(model: LoraSearchModel): LoraSearchVersion {
    const id = chosen[model.model_id];
    return (
      model.versions.find((ver) => ver.version_id === id) ?? model.versions[0]
    );
  }

  function effectiveState(ver: LoraSearchVersion): LoraState | null {
    if (loras.state === "ready") {
      return (
        loras.list.find((one) => one.version_id === ver.version_id)?.state ??
        null
      );
    }
    return ver.installed_state;
  }

  function stateLabel(state: LoraState): string {
    switch (state) {
      case "ready":
        return "導入済み";
      case "waiting":
        return "取得待ち";
      case "fetching":
        return "取得中";
      case "failed":
        return "失敗";
      case "stopped":
        return "中止";
    }
  }

  async function runSearch(cursor: string | null, snapshot: SearchSnapshot) {
    activeController?.abort();
    const controller = new AbortController();
    activeController = controller;
    const gen = ++searchGeneration;

    searching = cursor === null;
    loadingMore = cursor !== null;
    error = null;
    needsKey = false;
    installError = null;
    try {
      const result = await searchLoras(
        {
          site: snapshot.site,
          q: snapshot.q,
          base_model: snapshot.base_model,
          sort: snapshot.sort,
          cursor: cursor ?? undefined,
        },
        controller.signal,
      );
      if (gen !== searchGeneration || controller.signal.aborted) {
        return;
      }
      if (cursor === null) {
        items = result.items;
        chosen = {};
        activeSnapshot = snapshot;
      } else {
        const seen = new Set(items.map((one) => one.model_id));
        items = [
          ...items,
          ...result.items.filter((one) => !seen.has(one.model_id)),
        ];
      }
      nextCursor = result.next_cursor;
      searched = true;
    } catch (caught) {
      if (gen !== searchGeneration || controller.signal.aborted) {
        return;
      }
      if (caught instanceof Refused) {
        error = caught.message;
        needsKey =
          caught.needsKey || caught.status === 401 || caught.status === 403;
      } else {
        error = caught instanceof Error ? caught.message : String(caught);
      }
    } finally {
      if (gen === searchGeneration) {
        searching = false;
        loadingMore = false;
        if (activeController === controller) {
          activeController = null;
        }
      }
    }
  }

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (!loras.installs) {
      return;
    }
    void runSearch(null, {
      site,
      q: query,
      base_model: baseModel,
      sort,
    });
  }

  function loadMore() {
    if (
      !loras.installs ||
      searching ||
      loadingMore ||
      nextCursor === null ||
      activeSnapshot === null
    ) {
      return;
    }
    void runSearch(nextCursor, activeSnapshot);
  }

  async function install(model: LoraSearchModel, ver: LoraSearchVersion) {
    if (!loras.installs || installing[ver.version_id]) {
      return;
    }
    installError = null;
    installing = { ...installing, [ver.version_id]: true };
    try {
      const source = `${model.site}/models/${model.model_id}?modelVersionId=${ver.version_id}`;
      await loras.add({ source });
    } catch (caught) {
      installError = caught instanceof Error ? caught.message : String(caught);
    } finally {
      const next = { ...installing };
      delete next[ver.version_id];
      installing = next;
    }
  }

  function openSettings(event: MouseEvent) {
    event.preventDefault();
    go("settings");
  }
</script>

<div class="lora-search">
  <form class="search-form" aria-label="Civitai検索" {onsubmit}>
    <div class="controls">
      <div class="field site">
        <label class="label" for="lora-search-site">サイト</label>
        <select
          id="lora-search-site"
          disabled={!loras.installs}
          bind:value={site}
        >
          <option value="civitai.com">Civitai</option>
          <option value="civitai.red">Civitai.red</option>
        </select>
      </div>
      <div class="field base">
        <label class="label" for="lora-search-base">ベースモデル</label>
        <select
          id="lora-search-base"
          disabled={!loras.installs}
          bind:value={baseModel}
        >
          <option value="">すべて</option>
          {#each BASE_MODELS as model (model)}
            <option value={model}>{model}</option>
          {/each}
        </select>
      </div>
      <div class="field sort">
        <label class="label" for="lora-search-sort">並び順</label>
        <select
          id="lora-search-sort"
          disabled={!loras.installs}
          bind:value={sort}
        >
          {#each SORTS as [value, label] (value)}
            <option {value}>{label}</option>
          {/each}
        </select>
      </div>
    </div>
    <div class="field">
      <label class="label" for="lora-search-q">キーワード</label>
      <div class="row">
        <input
          id="lora-search-q"
          type="search"
          autocomplete="off"
          disabled={!loras.installs}
          bind:value={query}
        />
        <button
          class="btn primary"
          type="submit"
          disabled={!loras.installs}
          aria-busy={searching}
        >
          {#if searching}<span class="spinner" aria-hidden="true"
            ></span>{/if}検索
        </button>
      </div>
    </div>
  </form>

  {#if error !== null}
    <p class="msg error" role="alert">
      {error}
      {#if needsKey}
        <a class="settings-link" href="/settings" onclick={openSettings}
          >設定画面でAPIキーを確認</a
        >
      {/if}
    </p>
  {/if}

  {#if installError !== null}
    <p class="msg error" role="alert">
      導入できませんでした: {installError}
    </p>
  {/if}

  {#if searched && !searching && items.length === 0 && error === null}
    <p class="msg">該当するLoRAが見つかりませんでした。</p>
  {:else if items.length > 0}
    <ul class="lines results" aria-label="検索結果">
      {#each items as model (model.model_id)}
        {@const ver = currentVersion(model)}
        {@const state = effectiveState(ver)}
        <li data-search-model={model.model_id}>
          <span class="preview">
            {#if ver.preview !== null}
              <img src={ver.preview} alt="" loading="lazy" />
            {:else}
              <span class="none">画像なし</span>
            {/if}
          </span>
          <div class="text">
            <p class="name">{model.name}</p>
            <p class="meta">
              {#if model.creator !== ""}
                <span>{model.creator}</span>
              {/if}
              <span>{model.downloads.toLocaleString()} DL</span>
            </p>
            <div class="version-row">
              <select
                class="compact"
                aria-label={`${model.name}のバージョン`}
                value={ver.version_id}
                onchange={(event) => {
                  const id = Number(
                    (event.currentTarget as HTMLSelectElement).value,
                  );
                  chosen = { ...chosen, [model.model_id]: id };
                }}
              >
                {#each model.versions as one (one.version_id)}
                  <option value={one.version_id}>{one.name}</option>
                {/each}
              </select>
              <span class="ver-meta">
                {ver.base_model || "不明"} / {ver.family === null
                  ? "系統が未定"
                  : familyLabel(ver.family)} / {megabytes(ver.size)}
              </span>
            </div>
            {#if ver.trained_words.length > 0}
              <p class="words">{ver.trained_words.join(", ")}</p>
            {/if}
          </div>
          <div class="actions">
            {#if state === null}
              <button
                class="btn compact accent"
                type="button"
                disabled={!loras.installs || installing[ver.version_id]}
                aria-busy={installing[ver.version_id] ?? false}
                onclick={() => void install(model, ver)}
              >
                {#if installing[ver.version_id]}<span
                    class="spinner"
                    aria-hidden="true"
                  ></span>{/if}導入
              </button>
            {:else}
              <span class="state-badge">{stateLabel(state)}</span>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
    {#if nextCursor !== null}
      <div class="more-row">
        <button
          class="btn"
          type="button"
          disabled={!loras.installs || searching || loadingMore}
          aria-busy={loadingMore}
          onclick={loadMore}
        >
          {#if loadingMore}<span class="spinner" aria-hidden="true"
            ></span>{/if}もっと見る
        </button>
      </div>
    {/if}
  {/if}
</div>

<style lang="sass">
  .lora-search
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .search-form
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .controls
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)

    .field
      flex: 1 1 140px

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

    .btn
      flex-shrink: 0
      min-height: 44px

  input, select:not(.compact)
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

  .settings-link
    margin-left: var(--sp-2)
    color: var(--c-link)
    text-decoration: underline

  .results > li
    align-items: flex-start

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

  .version-row
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    margin-top: var(--sp-1)

  .ver-meta
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .words
    margin: var(--sp-1) 0 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  .state-badge
    padding: var(--sp-1) var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    white-space: nowrap

  .more-row
    display: flex
    justify-content: center

  @media (max-width: 767px)
    .results > li
      flex-wrap: wrap

    .actions
      width: 100%
      justify-content: flex-end
</style>
