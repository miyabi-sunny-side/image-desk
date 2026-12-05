<script lang="ts">
  // The tag dictionary: where it stands, fetching or updating it, stopping a fetch, removing it,
  // and the sources it is made from with their licenses.
  import ConfirmModal from "./ConfirmModal.svelte";
  import { dictionary } from "./dictionary.svelte";
  import Icon from "./Icon.svelte";
  import { amount, sourceName, stageName, standing } from "./tagwords";
  import { onDate } from "./words";

  let removing = $state(false);
  let removeButton = $state<HTMLButtonElement | undefined>();

  const status = $derived(dictionary.status);
  const stands = $derived(status === null ? null : standing(status));
  const progress = $derived(status?.fetch ?? null);

  async function remove() {
    removing = false;
    await dictionary.remove();
  }

  function keep() {
    removing = false;
    removeButton?.focus();
  }
</script>

<section
  class="card section dictionary"
  aria-labelledby="dictionary-title"
  data-standing={stands}
>
  <h2 id="dictionary-title">タグ辞典</h2>
  {#if dictionary.state === "loading"}
    <p class="msg">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if dictionary.state === "error" || status === null}
    <p class="msg error">
      辞典の状態を読み込めませんでした
      <button
        class="btn compact"
        type="button"
        onclick={() => void dictionary.load()}
      >
        再試行
      </button>
    </p>
  {:else}
    <dl class="facts">
      <dt>状態</dt>
      <dd>
        {#if status.installed === null}
          未取得
        {:else if status.current}
          導入済み（最新）
        {:else}
          導入済み・新しいバージョンがあります
        {/if}
      </dd>
      {#if status.installed !== null}
        <dt>バージョン</dt>
        <dd>{status.installed.version}</dd>
        <dt>語数</dt>
        <dd>{status.installed.tags.toLocaleString("en-US")} 語</dd>
        <dt>作成</dt>
        <dd>{onDate(status.installed.built)}</dd>
      {/if}
      {#if !status.current}
        <dt>最新のバージョン</dt>
        <dd>{status.latest}</dd>
      {/if}
      <dt>制限カテゴリ</dt>
      <dd>
        {status.restricted_categories ? "表示する" : "隠す"}
        <span class="muted">（サーバーの環境変数で決まります）</span>
      </dd>
    </dl>

    {#if stands === "running" && progress !== null}
      <div class="progress" role="status" aria-live="polite">
        <p class="what">
          <span class="spinner" aria-hidden="true"></span>
          {progress.stage === null ? "準備中" : stageName(progress.stage)}
          {#if progress.source !== null}・{sourceName(progress.source)}{/if}
          {#if amount(progress) !== ""}<span class="muted"
              >{amount(progress)}</span
            >{/if}
        </p>
        <div class="meter" aria-hidden="true">
          <div
            class="done"
            style:width="{Math.round((dictionary.share ?? 0) * 100)}%"
          ></div>
        </div>
      </div>
    {:else if stands === "failed"}
      <div class="problem" role="alert">
        <p class="msg error">
          取得に失敗しました。取得し終えた出典は次の取得で使います。
        </p>
        <p class="msg error">{progress?.error ?? ""}</p>
      </div>
    {:else if stands === "stopped"}
      <p class="msg" role="status">取得を中止しました。辞典は前のままです。</p>
    {/if}

    {#if dictionary.failure !== null}
      <p class="msg error" role="alert">
        できませんでした: {dictionary.failure}
      </p>
    {/if}

    <!-- one place for the fetch: stopped while it runs, else asked for while there is a
         version to fetch; the dictionary is removed only while there is one -->
    {#if stands !== "current" || status.installed !== null}
      <div class="actions">
        {#if stands === "running"}
          <button
            class="btn danger"
            type="button"
            onclick={() => void dictionary.cancel()}
          >
            中止
          </button>
        {:else if stands !== "current"}
          <button
            class="btn"
            type="button"
            onclick={() => void dictionary.fetch()}
          >
            <Icon name="download" />{status.installed === null
              ? "取得"
              : "更新"}
          </button>
        {/if}
        {#if status.installed !== null}
          <button
            class="btn danger"
            type="button"
            bind:this={removeButton}
            disabled={stands === "running"}
            onclick={() => (removing = true)}
          >
            <Icon name="trash" />削除
          </button>
        {/if}
      </div>
    {/if}

    <details class="fold">
      <summary>出典とライセンス</summary>
      <ul class="sources">
        {#each status.sources as source (source.name)}
          <li>
            <span class="source-name">{sourceName(source.name)}</span>
            <a
              href={source.home ?? source.url}
              rel="noreferrer"
              target="_blank"
            >
              {source.home ?? source.url}
            </a>
            <span class="muted">{source.license}</span>
          </li>
        {/each}
      </ul>
    </details>
  {/if}
</section>

{#if removing}
  <ConfirmModal
    title="辞典を削除"
    message="タグ辞典を削除します。上書きした語は残ります。"
    action="削除する"
    onconfirm={() => void remove()}
    onclose={keep}
  />
{/if}

<style lang="sass">
  .facts
    display: grid
    grid-template-columns: auto minmax(0, 1fr)
    gap: var(--sp-1) var(--sp-4)
    margin: 0
    font-size: var(--fs-sm)

    dt
      color: var(--c-muted)

    dd
      margin: 0
      overflow-wrap: anywhere

  .muted
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .progress
    display: flex
    flex-direction: column
    gap: var(--sp-2)

    .what
      display: flex
      flex-wrap: wrap
      align-items: center
      gap: var(--sp-1) var(--sp-2)
      margin: 0
      font-size: var(--fs-sm)

    .spinner
      margin-right: 0

  .actions
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .problem
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .sources
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none
    font-size: var(--fs-sm)

    li
      display: flex
      flex-wrap: wrap
      gap: 0 var(--sp-2)

    a
      overflow-wrap: anywhere

  .source-name
    min-width: 7em
    font-weight: 500
</style>
