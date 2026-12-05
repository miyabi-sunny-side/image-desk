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
  class="dictionary"
  aria-labelledby="dictionary-title"
  data-standing={stands}
>
  <h2 id="dictionary-title">タグ辞典</h2>
  {#if dictionary.state === "loading"}
    <p class="state-line">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if dictionary.state === "error" || status === null}
    <div class="row">
      <p class="error">辞典の状態を読み込めませんでした</p>
      <button class="btn" type="button" onclick={() => void dictionary.load()}>
        再試行
      </button>
    </div>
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
        <dd class="code">{status.installed.version}</dd>
        <dt>語数</dt>
        <dd>{status.installed.tags.toLocaleString("en-US")} 語</dd>
        <dt>作成</dt>
        <dd>{onDate(status.installed.built)}</dd>
      {/if}
      {#if !status.current}
        <dt>最新のバージョン</dt>
        <dd class="code">{status.latest}</dd>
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
        <div class="bar" aria-hidden="true">
          <div
            class="done"
            style:width="{Math.round((dictionary.share ?? 0) * 100)}%"
          ></div>
        </div>
      </div>
    {:else if stands === "failed"}
      <div class="problem" role="alert">
        <p class="error">
          取得に失敗しました。取得し終えた出典は次の取得で使います。
        </p>
        <p class="cause">{progress?.error ?? ""}</p>
      </div>
    {:else if stands === "stopped"}
      <p class="muted" role="status">
        取得を中止しました。辞典は前のままです。
      </p>
    {/if}

    {#if dictionary.failure !== null}
      <p class="error" role="alert">できませんでした: {dictionary.failure}</p>
    {/if}

    <div class="actions">
      {#if stands === "running"}
        <button
          class="btn"
          type="button"
          onclick={() => void dictionary.cancel()}
        >
          中止
        </button>
      {:else}
        <button
          class="btn"
          type="button"
          disabled={stands === "current"}
          onclick={() => void dictionary.fetch()}
        >
          <Icon name="download" />{status.installed === null ? "取得" : "更新"}
        </button>
      {/if}
      <button
        class="btn"
        type="button"
        bind:this={removeButton}
        disabled={status.installed === null || stands === "running"}
        onclick={() => (removing = true)}
      >
        <Icon name="trash" />削除
      </button>
    </div>

    <h3>出典とライセンス</h3>
    <ul class="sources">
      {#each status.sources as source (source.name)}
        <li>
          <span class="source-name">{sourceName(source.name)}</span>
          <a href={source.home ?? source.url} rel="noreferrer" target="_blank">
            {source.home ?? source.url}
          </a>
          <span class="muted">{source.license}</span>
        </li>
      {/each}
    </ul>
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
  .dictionary
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  h2
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

  h3
    margin: var(--sp-2) 0 0
    font-size: var(--fs-md)
    font-weight: 600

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

  .code
    font-variant-numeric: tabular-nums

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

  // how much of the stage is done (DESIGN.md, 一覧と状態)
  .bar
    height: 8px
    border-radius: var(--radius-sm)
    background: var(--c-border)
    overflow: hidden

    .done
      height: 100%
      background: var(--c-accent)

  .row, .actions
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)

    &:disabled
      opacity: 0.5
      cursor: default

  .problem
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .error, .cause
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  p.muted
    margin: 0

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

  .state-line
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
