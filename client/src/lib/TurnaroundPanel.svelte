<script lang="ts">
  // Reusable 360-degree turnaround & VGGT geometry estimation panel.
  // Lists turnarounds, shows Step 1 / VGGT progress, previews extracted angle frames,
  // allows saving any angle frame directly onto the shelf, and lets the user run VGGT, cancel, or delete.
  import { onMount, tick, untrack } from "svelte";

  import {
    cancelTurnaround,
    deleteTurnaround,
    fetchTurnarounds,
    finalSmall,
    runTurnaroundVggt,
    saveTurnaroundFrame,
    turnaroundFrameUrl,
    turnaroundVideoUrl,
    type Turnaround,
  } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import { edit } from "./edit.svelte";
  import { feed } from "./feed.svelte";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import { go } from "./router.svelte";
  import { toolUnavailableReason } from "./tools";

  const POLL_MS = 2000;

  let {
    onselect,
    selectedId = null,
  }: {
    /** Optional callback when used as a turnaround picker (e.g. from the 3D model screen). */
    onselect?: (turnaround: Turnaround) => void;
    selectedId?: number | null;
  } = $props();

  let items = $state<Turnaround[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let savedNotice = $state<string | null>(null);
  let busyId = $state<number | null>(null);
  let savingKey = $state<string | null>(null);
  let deleting = $state<Turnaround | null>(null);
  let previewFrame = $state<{ item: Turnaround; idx: number } | null>(null);

  const vggtUnavailable = $derived(
    toolUnavailableReason(models.tools, "vggt-geometry"),
  );
  const hasActive = $derived(
    items.some(
      (t) =>
        t.state === "waiting" ||
        t.state === "running" ||
        t.vggt_state === "waiting" ||
        t.vggt_state === "running",
    ),
  );

  async function load() {
    loading = true;
    error = null;
    try {
      items = await fetchTurnarounds();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function refresh() {
    try {
      items = await fetchTurnarounds();
    } catch {
      // Transient background refresh failures retry on the next tick or queue update.
    }
  }

  onMount(() => {
    void load();
  });

  // Refresh immediately when the queue long-poll or turnaround creation reports a change.
  let lastReads = feed.reads;
  let lastBump = edit.turnaroundBump;
  $effect(() => {
    const reads = feed.reads;
    const bump = edit.turnaroundBump;
    untrack(() => {
      if (reads !== lastReads || bump !== lastBump) {
        lastReads = reads;
        lastBump = bump;
        void refresh();
      }
    });
  });

  // Poll while any turnaround Step 1 or VGGT job is waiting or running.
  $effect(() => {
    if (!hasActive) {
      return;
    }
    const timer = setInterval(() => {
      void refresh();
    }, POLL_MS);
    return () => clearInterval(timer);
  });

  function stateLabel(state: string): string {
    switch (state) {
      case "idle":
        return "未実行";
      case "waiting":
        return "待機中";
      case "running":
        return "実行中";
      case "done":
        return "完了";
      case "failed":
        return "失敗";
      case "cancelled":
        return "中止";
      default:
        return state;
    }
  }

  function angleLabel(total: number, idx: number): string {
    if (total <= 0) return "0°";
    const deg = Math.round((360 / total) * idx);
    return `${deg}°`;
  }

  async function saveFrame(item: Turnaround, idx: number) {
    const key = `${item.id}:${idx}`;
    if (savingKey !== null) return;
    savingKey = key;
    error = null;
    savedNotice = null;
    try {
      const saved = await saveTurnaroundFrame(item.id, idx);
      await feed.refresh();
      savedNotice = `フレーム ${idx + 1}（${angleLabel(item.frames.length, idx)}）を画像 #${saved.id} として棚へ保存しました`;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      savingKey = null;
    }
  }

  async function startVggt(item: Turnaround) {
    busyId = item.id;
    error = null;
    try {
      const updated = await runTurnaroundVggt(item.id);
      items = items.map((t) => (t.id === updated.id ? updated : t));
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busyId = null;
    }
  }

  async function stopItem(item: Turnaround) {
    busyId = item.id;
    error = null;
    try {
      const updated = await cancelTurnaround(item.id);
      items = items.map((t) => (t.id === updated.id ? updated : t));
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busyId = null;
    }
  }

  async function confirmRemove() {
    if (deleting === null) return;
    const item = deleting;
    deleting = null;
    busyId = item.id;
    error = null;
    try {
      await deleteTurnaround(item.id);
      items = items.filter((t) => t.id !== item.id);
      await tick();
      (
        document.querySelector<HTMLElement>(
          ".turnaround-panel [data-delete-turnaround]",
        ) ??
        document.querySelector<HTMLElement>(
          ".turnaround-panel [data-refresh-turnarounds]",
        )
      )?.focus();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busyId = null;
    }
  }
</script>

<section class="turnaround-panel" aria-label="360度ターンアラウンド一覧">
  <header class="panel-head">
    <h2>360 度ターンアラウンド &amp; VGGT</h2>
    <button
      type="button"
      class="btn compact"
      data-refresh-turnarounds
      onclick={() => void load()}
    >
      更新
    </button>
  </header>

  {#if error !== null}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if savedNotice !== null}
    <p class="saved-notice" role="status">{savedNotice}</p>
  {/if}

  {#if loading}
    <p class="state">読み込み中…</p>
  {:else if items.length === 0}
    <p class="state">
      360°回転はまだありません。左の入力パネルで絵を選んで「360°回転を作成」を押すと、動画と各角度のフレームがここに並びます。
    </p>
  {:else}
    <ul class="ta-list">
      {#each items as item (item.id)}
        <li
          class="card ta-item"
          class:selected={selectedId === item.id}
          data-turnaround-id={item.id}
        >
          <div class="ta-top">
            <img
              class="src-thumb"
              src={finalSmall(item.source_picture)}
              alt="元画像 #{item.source_picture}"
            />
            <div class="ta-meta">
              <p class="title">
                ターンアラウンド #{item.id}（元画像 #{item.source_picture}）
              </p>
              <p class="badges">
                <span class="badge" data-step="turnaround">
                  360度動画: {stateLabel(item.state)}
                </span>
                <span class="badge" data-step="vggt">
                  VGGT: {stateLabel(item.vggt_state)}
                </span>
                {#if item.frames.length > 0}
                  <span class="badge">{item.frames.length}フレーム</span>
                {/if}
                {#if item.seed != null}
                  <span class="badge">seed {item.seed}</span>
                {/if}
                {#if item.vggt_cameras_file !== null}
                  <span class="badge">カメラ推定済み</span>
                {/if}
              </p>
              {#if item.error !== null}
                <p class="error">{item.error}</p>
              {/if}
            </div>
            <div class="ta-actions">
              {#if onselect !== undefined && item.state === "done" && item.frames.length > 0}
                <button
                  type="button"
                  class="btn compact accent"
                  aria-pressed={selectedId === item.id}
                  onclick={() => onselect?.(item)}
                >
                  {selectedId === item.id ? "選択中" : "これを使う"}
                </button>
              {/if}
              {#if item.state === "waiting" || item.state === "running" || item.vggt_state === "waiting" || item.vggt_state === "running"}
                <button
                  type="button"
                  class="btn compact danger"
                  disabled={busyId === item.id}
                  onclick={() => void stopItem(item)}
                >
                  中止
                </button>
              {:else if item.state === "done" && item.frames.length > 0}
                {#if onselect === undefined}
                  <button
                    type="button"
                    class="btn compact"
                    onclick={() => go("models3d")}
                  >
                    3D化へ
                  </button>
                {/if}
                <button
                  type="button"
                  class="btn compact"
                  data-run-vggt
                  disabled={busyId === item.id || vggtUnavailable !== null}
                  title={vggtUnavailable ?? undefined}
                  onclick={() => void startVggt(item)}
                >
                  {item.vggt_state === "done" ? "VGGT 再実行" : "VGGT 実行"}
                </button>
              {/if}
              <button
                type="button"
                class="btn compact danger"
                data-delete-turnaround
                disabled={busyId === item.id}
                onclick={() => (deleting = item)}
              >
                削除
              </button>
            </div>
          </div>

          {#if vggtUnavailable !== null && item.state === "done" && item.frames.length > 0}
            <p class="hint">{vggtUnavailable}</p>
          {/if}

          {#if item.video_file !== null}
            <div class="video-row">
              <video
                class="ta-video"
                src={turnaroundVideoUrl(item.id)}
                controls
                loop
                muted
                playsinline
              ></video>
              <a
                class="btn compact"
                href={turnaroundVideoUrl(item.id)}
                download="turnaround-{item.id}.mp4"
              >
                MP4 を保存
              </a>
            </div>
          {/if}

          {#if item.frames.length > 0}
            <div class="frames-strip" aria-label="切り出しフレーム一覧">
              {#each item.frames as _, idx (idx)}
                {@const deg = angleLabel(item.frames.length, idx)}
                {@const key = `${item.id}:${idx}`}
                <div class="frame-card">
                  <button
                    type="button"
                    class="frame-open"
                    data-frame-open={idx}
                    title="フレーム {idx + 1}（{deg}）を拡大"
                    onclick={() => (previewFrame = { item, idx })}
                  >
                    <img
                      class="checker frame-thumb"
                      src={turnaroundFrameUrl(item.id, idx)}
                      alt="フレーム {idx + 1}"
                    />
                    <span class="frame-deg">{deg}</span>
                  </button>
                  <button
                    type="button"
                    class="btn compact frame-save"
                    data-save-frame={idx}
                    disabled={savingKey !== null}
                    aria-busy={savingKey === key}
                    onclick={() => void saveFrame(item, idx)}
                  >
                    棚へ保存
                  </button>
                </div>
              {/each}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if previewFrame !== null}
  {@const current = previewFrame}
  {@const total = current.item.frames.length}
  {@const deg = angleLabel(total, current.idx)}
  <Modal
    title="ターンアラウンド #{current.item.id} — フレーム {current.idx +
      1}/{total}（{deg}）"
    size="wide"
    onclose={() => {
      const { item: prevItem, idx: prevIdx } = current;
      previewFrame = null;
      void tick().then(() =>
        document
          .querySelector<HTMLElement>(
            `[data-turnaround-id="${prevItem.id}"] [data-frame-open="${prevIdx}"]`,
          )
          ?.focus(),
      );
    }}
  >
    <div class="preview-wrap">
      <img
        class="checker preview-img"
        src={turnaroundFrameUrl(current.item.id, current.idx)}
        alt="フレーム {current.idx + 1}（{deg}）"
      />
      <div class="preview-bar">
        <button
          type="button"
          class="btn compact"
          disabled={total <= 1}
          onclick={() =>
            (previewFrame = {
              item: current.item,
              idx: (current.idx - 1 + total) % total,
            })}
        >
          前の角度
        </button>
        <button
          type="button"
          class="btn compact accent"
          disabled={savingKey !== null}
          onclick={() => void saveFrame(current.item, current.idx)}
        >
          この角度（{deg}）を棚へ保存
        </button>
        <button
          type="button"
          class="btn compact"
          disabled={total <= 1}
          onclick={() =>
            (previewFrame = {
              item: current.item,
              idx: (current.idx + 1) % total,
            })}
        >
          次の角度
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if deleting !== null}
  {@const target = deleting}
  <ConfirmModal
    title="ターンアラウンドを削除"
    message="ターンアラウンド #{target.id} を削除します。抽出されたフレームと動画も削除されます。"
    action="削除する"
    onconfirm={() => void confirmRemove()}
    onclose={() => {
      const id = target.id;
      deleting = null;
      void tick().then(() =>
        document
          .querySelector<HTMLElement>(
            `[data-turnaround-id="${id}"] [data-delete-turnaround]`,
          )
          ?.focus(),
      );
    }}
  />
{/if}

<style lang="sass">
  .turnaround-panel
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    width: 100%

  .panel-head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

    h2
      margin: 0
      font-size: var(--fs-md)

  .ta-list
    list-style: none
    margin: 0
    padding: 0
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .ta-item
    display: flex
    flex-direction: column
    gap: var(--sp-2)

    &.selected
      border-color: var(--c-accent)

  .ta-top
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)

  .src-thumb
    width: 56px
    height: 56px
    flex: 0 0 56px
    border-radius: var(--radius-sm)
    border: 1px solid var(--c-border)
    object-fit: cover

  .video-row
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .ta-video
    width: 192px
    max-width: 100%
    border-radius: var(--radius-sm)
    border: 1px solid var(--c-border)
    background: var(--c-surface)

  .ta-meta
    flex: 1 1 220px
    min-width: 0
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .title, .badges, .error, .hint, .saved-notice
    margin: 0

  .title
    font-weight: 600
    font-size: var(--fs-sm)

  .badges
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .badge
    font-size: var(--fs-xs)
    padding: 1px var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)

  .ta-actions
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)

  .frames-strip
    display: flex
    gap: var(--sp-2)
    overflow-x: auto
    padding-bottom: var(--sp-1)

  .frame-card
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    flex: 0 0 88px

  .frame-open
    position: relative
    padding: 0
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    cursor: pointer
    overflow: hidden

    &:hover
      border-color: var(--c-accent)

  .frame-thumb
    display: block
    width: 86px
    height: 86px
    object-fit: cover

  .frame-deg
    position: absolute
    bottom: 2px
    right: 2px
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600

  .frame-save
    width: 100%
    padding: 0 var(--sp-1)
    font-size: var(--fs-xs)

  .preview-wrap
    display: flex
    flex-direction: column
    align-items: center
    gap: var(--sp-3)

  .preview-img
    max-width: 100%
    max-height: 60dvh
    border-radius: var(--radius-md)
    border: 1px solid var(--c-border)
    object-fit: contain

  .preview-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: center
    gap: var(--sp-2)

  .saved-notice
    color: var(--c-accent-text)
    font-size: var(--fs-sm)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .hint
    color: var(--c-muted)
    font-size: var(--fs-xs)
</style>
