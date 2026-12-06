<script lang="ts">
  import { tick } from "svelte";

  import type { Gacha } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import { feed } from "./feed.svelte";
  import GachaBlock from "./GachaBlock.svelte";
  import HoldNotice from "./HoldNotice.svelte";

  let {
    now,
    onopen,
    onreuse,
    onfinal,
    onmenu,
  }: {
    now: number;
    onopen: (id: number) => void;
    onreuse: (gacha: Gacha) => void;
    /** Asks for the finished picture of a candidate. */
    onfinal?: (id: number) => void;
    /** Asks for the menu of a candidate. */
    onmenu?: (event: MouseEvent | KeyboardEvent, id: number) => void;
  } = $props();

  /** The gacha asked to be deleted, until it is or that is called off. */
  let deleting = $state<Gacha | null>(null);

  async function remove(gacha: Gacha) {
    deleting = null;
    const done = await feed.attempt(() => feed.remove(gacha.id));
    await tick();
    // the keys go on from the cell they act on now, or back to the button
    const to = done
      ? document.querySelector<HTMLElement>(
          '[data-region="candidates"] [data-cell][tabindex="0"]',
        )
      : null;
    (to ?? menuButton(gacha.id))?.focus();
  }

  /** The button of what is done with gacha `id`, where its deletion is asked for. */
  function menuButton(id: number): HTMLElement | null {
    return document.querySelector<HTMLElement>(
      `[data-gacha="${id}"] [data-menu]`,
    );
  }

  /** Cancels what is still to be drawn of `gacha`; the keys go on from its first cell. */
  async function cancel(gacha: Gacha) {
    const from = document.activeElement;
    await feed.attempt(() => feed.cancel(gacha.id));
    await tick();
    // unless the keys went elsewhere meanwhile
    const now = document.activeElement;
    if (now !== from && now !== document.body && now !== null) {
      return;
    }
    const first = gacha.candidates[0]?.id;
    document
      .querySelector<HTMLElement>(
        `[data-gacha="${gacha.id}"] [data-cell][data-id="${first}"]`,
      )
      ?.focus();
  }

  function keep(gacha: Gacha) {
    deleting = null;
    void tick().then(() => menuButton(gacha.id)?.focus());
  }

  // the cell the keys act on: the one last in focus while it is shown, else the first
  const current = $derived(
    feed.current !== null && feed.find(feed.current) !== null
      ? feed.current
      : (feed.gachas[0]?.candidates[0]?.id ?? null),
  );
</script>

<section class="feed" data-region="candidates" aria-label="候補フィード">
  {#if feed.offline}
    <p class="notice error" role="status">
      <span class="spinner" aria-hidden="true"></span>サーバーに接続できません
    </p>
  {:else if feed.comfyuiError !== null}
    <div class="notice" role="status">
      <p class="error">ComfyUI に届かないため、生成を待っています</p>
      <details>
        <summary>詳細</summary>
        <p class="cause">{feed.comfyuiError}</p>
      </details>
    </div>
  {/if}
  <HoldNotice />
  {#if feed.failure !== null}
    <p class="notice error" role="alert">できませんでした: {feed.failure}</p>
  {/if}
  {#if feed.state === "loading"}
    <p class="state">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if feed.state === "error"}
    <div class="state-wrap">
      <p class="state error">ガチャを読み込めませんでした</p>
      <button class="btn" type="button" onclick={() => void feed.start()}>
        再試行
      </button>
    </div>
  {:else if feed.gachas.length === 0}
    <p class="empty">
      ガチャはまだありません。プロンプトを書いて回すと、ここに候補が並びます
    </p>
  {:else}
    {#each feed.gachas as gacha (gacha.id)}
      <GachaBlock
        {gacha}
        {current}
        {now}
        {onopen}
        onfocus={(id) => (feed.current = id)}
        {onreuse}
        {onfinal}
        {onmenu}
        oncancel={(gacha) => void cancel(gacha)}
        ondelete={(gacha) => (deleting = gacha)}
      />
    {/each}
    {#if feed.moreGachas}
      <button
        class="btn more"
        type="button"
        onclick={() => void feed.attempt(() => feed.moreOfGachas())}
      >
        もっと見る
      </button>
    {/if}
  {/if}
</section>

{#if deleting !== null}
  {@const gacha = deleting}
  <ConfirmModal
    title="ガチャを削除"
    message="候補 {gacha.candidates
      .length} 枚の下書きを削除します。描画済みの画像は残ります。"
    action="削除する"
    onconfirm={() => void remove(gacha)}
    onclose={() => keep(gacha)}
  />
{/if}

<style lang="sass">
  .feed
    display: flex
    flex-direction: column
    gap: var(--sp-4)
    min-width: 0

    // a line between a gacha and the one before it
    > :global(.gacha + .gacha)
      padding-top: var(--sp-4)
      border-top: 1px solid var(--c-border)

  .notice
    margin: 0
    font-size: var(--fs-sm)
    color: var(--c-muted)

    p
      margin: 0

  .error
    color: var(--c-danger)

  .cause
    overflow-wrap: anywhere

  summary
    cursor: pointer

  .state
    margin: 0

  .empty
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .more
    align-self: center
</style>
