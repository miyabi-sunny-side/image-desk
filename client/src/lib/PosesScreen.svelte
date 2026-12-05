<script lang="ts">
  // 3D Pose management screen (`/poses`): list/search saved poses, drag-and-drop external
  // PNG/ZIP import, create/edit poses with the Three.js PoseEditor, and send to Gacha ControlNet.
  import { onMount, tick, untrack } from "svelte";

  import {
    controlImageUrl,
    deletePose,
    extractPoseFromPicture,
    fetchFinals,
    fetchPoses,
    finalSmall,
    importPoseFiles,
    type Final,
    type Pose,
  } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import { form } from "./draft.svelte";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import { models } from "./models.svelte";
  import { poseExtract } from "./poseExtract.svelte";
  import PoseEditor from "./PoseEditor.svelte";
  import { consumePoseModelId, go } from "./router.svelte";
  import { toolUnavailableReason } from "./tools";
  import TurnaroundPanel from "./TurnaroundPanel.svelte";

  let title = $state<HTMLElement | undefined>();
  let poses = $state<Pose[]>([]);
  let query = $state("");
  let loading = $state(true);
  let error = $state<string | null>(null);
  let importing = $state(false);
  let importError = $state<string | null>(null);
  let editing = $state<
    | { mode: "new"; modelId?: number | null }
    | { mode: "edit"; pose: Pose }
    | null
  >(null);
  let deleting = $state<Pose | null>(null);
  let pickingExtract = $state(false);
  let shelfFinals = $state<Final[]>([]);
  let shelfLoading = $state(false);
  let extracting = $state(false);
  let seenCompleted = poseExtract.completedCount;

  const sam3dUnavailable = $derived(
    toolUnavailableReason(models.tools, "sam-3d-body"),
  );

  async function openExtractPicker() {
    pickingExtract = true;
    shelfLoading = true;
    poseExtract.dismiss();
    try {
      const list = await fetchFinals(null, 40);
      shelfFinals = list.filter((f) => f.state === "done");
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      shelfLoading = false;
    }
  }

  async function startExtract(pictureId: number) {
    extracting = true;
    error = null;
    try {
      const job = await extractPoseFromPicture(pictureId);
      pickingExtract = false;
      poseExtract.track(job);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      extracting = false;
    }
  }

  async function load() {
    loading = true;
    error = null;
    try {
      poses = await fetchPoses(query);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function refresh() {
    try {
      poses = await fetchPoses(query);
    } catch {
      // Transient background refresh failures retry on the next tick.
    }
  }

  $effect(() => {
    title?.focus({ preventScroll: true });
  });

  onMount(() => {
    void load();
    const detach = poseExtract.attach();
    const pendingModel = consumePoseModelId();
    if (pendingModel !== null) {
      editing = { mode: "new", modelId: pendingModel };
    }
    return detach;
  });

  // Poll active pose extractions and refresh list when the queue long-poll reports new changes.
  let lastReads = feed.reads;
  $effect(() => {
    const reads = feed.reads;
    untrack(() => {
      if (reads !== lastReads) {
        lastReads = reads;
        if (poseExtract.active.length > 0) {
          void poseExtract.pollNow();
        }
        void refresh();
      }
    });
  });

  // Reload saved poses automatically when a tracked pose extraction finishes.
  $effect(() => {
    const count = poseExtract.completedCount;
    untrack(() => {
      if (count !== seenCompleted) {
        seenCompleted = count;
        void refresh();
      }
    });
  });

  function sendToGacha(pose: Pose) {
    form.applyPose(pose);
    go("gacha");
  }

  async function confirmRemovePose() {
    if (deleting === null) return;
    const pose = deleting;
    deleting = null;
    error = null;
    try {
      await deletePose(pose.id);
      poses = poses.filter((p) => p.id !== pose.id);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    await tick();
    title?.focus({ preventScroll: true });
  }

  async function handleImport(files: FileList | File[] | null | undefined) {
    if (!files || files.length === 0) return;
    importing = true;
    importError = null;
    try {
      const created = await importPoseFiles(files);
      poses = [created, ...poses.filter((p) => p.id !== created.id)];
    } catch (e) {
      importError = `取り込めませんでした: ${e instanceof Error ? e.message : String(e)}`;
    } finally {
      importing = false;
    }
  }

  function onDrop(event: DragEvent) {
    event.preventDefault();
    void handleImport(event.dataTransfer?.files);
  }

  function onFileInput(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const files = input.files;
    void handleImport(files).finally(() => {
      input.value = "";
    });
  }

  function previewOf(pose: Pose): number | null {
    return (
      pose.preview_image ??
      pose.openpose_image ??
      pose.depth_image ??
      pose.normal_image
    );
  }
</script>

<div class="screen poses-screen" data-screen="poses">
  <div class="screen-bar">
    <h1 tabindex="-1" bind:this={title}>ポーズ</h1>
    {#if editing === null}
      <input
        type="search"
        class="search"
        placeholder="名前・読み・タグで絞り込み"
        aria-label="ポーズを検索"
        bind:value={query}
        oninput={() => void load()}
      />
      <div class="end">
        <button
          type="button"
          class="btn compact"
          data-extract-from-picture
          disabled={sam3dUnavailable !== null || extracting}
          title={sam3dUnavailable ?? undefined}
          onclick={() => void openExtractPicker()}
        >
          画像から 3D ポーズを抽出
        </button>
        <button
          type="button"
          class="btn primary compact"
          onclick={() => (editing = { mode: "new" })}
        >
          新しく 3D ポーズを作る
        </button>
      </div>
    {/if}
  </div>

  {#if editing === null && sam3dUnavailable !== null}
    <p class="hint">SAM 3D Body: {sam3dUnavailable}</p>
  {/if}
  {#if poseExtract.notice !== null}
    <div
      class="notice-row"
      class:failed={poseExtract.notice.failed}
      role={poseExtract.notice.failed ? "alert" : "status"}
    >
      <span>{poseExtract.notice.text}</span>
      <button
        type="button"
        class="icon-btn"
        aria-label="通知を閉じる"
        title="通知を閉じる"
        onclick={() => poseExtract.dismiss()}
      >
        <Icon name="x" />
      </button>
    </div>
  {/if}

  {#if pickingExtract}
    <section class="card extract-picker" aria-label="抽出する棚画像を選択">
      <div class="picker-head">
        <h2>3D ポーズを抽出する棚画像を選択</h2>
        <button
          type="button"
          class="btn compact"
          onclick={() => (pickingExtract = false)}
        >
          閉じる
        </button>
      </div>
      {#if shelfLoading}
        <p class="state">棚画像を読み込み中…</p>
      {:else if shelfFinals.length === 0}
        <p class="state">棚に完了済みの画像がありません。</p>
      {:else}
        <ul class="picker-grid">
          {#each shelfFinals as pic (pic.id)}
            <li>
              <button
                type="button"
                class="picker-cell"
                disabled={extracting}
                onclick={() => void startExtract(pic.id)}
              >
                <img src={finalSmall(pic.id)} alt="棚画像 #{pic.id}" />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}

  {#if editing !== null}
    <PoseEditor
      initial={editing.mode === "edit" ? editing.pose : null}
      initialModelId={editing.mode === "new" ? (editing.modelId ?? null) : null}
      onsaved={(saved) => {
        poses = [saved, ...poses.filter((p) => p.id !== saved.id)];
        editing = null;
      }}
      onsend={(saved) => {
        poses = [saved, ...poses.filter((p) => p.id !== saved.id)];
        editing = null;
        sendToGacha(saved);
      }}
      oncancel={() => (editing = null)}
    />
  {:else}
    <section
      class="card import-zone"
      aria-label="外部ポーズ取り込み"
      ondragover={(e) => e.preventDefault()}
      ondrop={onDrop}
    >
      <p class="import-text">
        Posewright / Poseify などで出力した PNG 群または ZIP
        をドロップして取り込めます（OpenPose / Depth / Normal
        をファイル名から自動分類）。
      </p>
      <label class="btn compact file-btn">
        {importing ? "取り込み中…" : "PNG / ZIP を選択"}
        <input
          type="file"
          multiple
          accept=".zip,image/png,image/jpeg,image/webp"
          class="sr-only"
          disabled={importing}
          onchange={onFileInput}
        />
      </label>
      {#if importError !== null}
        <p class="error" role="alert">{importError}</p>
      {/if}
    </section>

    {#if loading}
      <p class="state">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if error !== null}
      <p class="state error" role="alert">{error}</p>
    {:else if poses.length === 0}
      <p class="state">
        保存済みポーズはありません。「新しく 3D ポーズを作る」または外部 PNG /
        ZIP の取り込みから追加できます。
      </p>
    {:else}
      <ul class="pose-list">
        {#each poses as pose (pose.id)}
          {@const thumb = previewOf(pose)}
          <li class="card pose-item" data-pose-id={pose.id}>
            <div class="pose-left">
              {#if thumb !== null}
                <img
                  class="thumb"
                  src={controlImageUrl(thumb)}
                  alt={pose.name}
                />
              {:else}
                <div class="thumb empty">3D</div>
              {/if}
              <div class="info">
                <p class="name">{pose.name}</p>
                {#if pose.tags.trim() !== ""}
                  <p class="tags">{pose.tags}</p>
                {/if}
                <p class="maps">
                  {#if pose.openpose_image !== null}<span>OpenPose</span>{/if}
                  {#if pose.depth_image !== null}<span>Depth</span>{/if}
                  {#if pose.normal_image !== null}<span>Normal</span>{/if}
                </p>
              </div>
            </div>
            <div class="pose-actions">
              <button
                type="button"
                class="btn compact"
                onclick={() => (editing = { mode: "edit", pose })}
              >
                編集
              </button>
              <button
                type="button"
                class="btn compact accent"
                onclick={() => sendToGacha(pose)}
              >
                ガチャへ送る
              </button>
              <button
                type="button"
                class="btn compact danger"
                data-delete-pose
                onclick={() => (deleting = pose)}
              >
                削除
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}

    <TurnaroundPanel />
  {/if}
</div>

{#if deleting !== null}
  {@const target = deleting}
  <ConfirmModal
    title="ポーズを削除"
    message="「{target.name}」を削除します。"
    action="削除する"
    onconfirm={() => void confirmRemovePose()}
    onclose={() => {
      const id = target.id;
      deleting = null;
      void tick().then(() =>
        document
          .querySelector<HTMLElement>(
            `[data-pose-id="${id}"] [data-delete-pose]`,
          )
          ?.focus(),
      );
    }}
  />
{/if}

<style lang="sass">
  .screen-bar > .end
    flex-wrap: wrap

  .search
    flex: 1 1 200px
    min-width: 0
    min-height: 36px
    padding: var(--sp-1) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  .import-zone
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)
    border-style: dashed

  .import-text
    margin: 0
    flex: 1 1 260px
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .file-btn
    position: relative
    cursor: pointer

  .sr-only
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip: rect(0, 0, 0, 0)

  .pose-list
    list-style: none
    margin: 0
    padding: 0
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .pose-item
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)

  .pose-left
    display: flex
    align-items: center
    gap: var(--sp-3)
    min-width: 0
    flex: 1 1 240px

  .thumb
    width: 64px
    height: 64px
    flex: 0 0 64px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    object-fit: cover
    background: var(--c-wash-base)

    &.empty
      display: flex
      align-items: center
      justify-content: center
      color: var(--c-muted)
      font-size: var(--fs-xs)

  .info
    min-width: 0
    display: flex
    flex-direction: column
    gap: 2px

  .name, .tags, .maps
    margin: 0

  .name
    font-weight: 600

  .tags
    color: var(--c-muted)
    font-size: var(--fs-sm)
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

  .maps
    display: flex
    gap: var(--sp-1)
    font-size: var(--fs-xs)
    color: var(--c-accent-text)

    span
      padding: 0 var(--sp-1)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)

  .pose-actions
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .hint
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .notice-row
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    margin: 0
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    font-size: var(--fs-sm)

    &.failed
      border-color: var(--c-danger)
      color: var(--c-danger)

  .extract-picker
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .picker-head
    display: flex
    align-items: center
    justify-content: space-between

    h2
      margin: 0
      font-size: var(--fs-md)

  .picker-grid
    list-style: none
    margin: 0
    padding: 0
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(72px, 1fr))
    gap: var(--sp-2)

  .picker-cell
    padding: 0
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: transparent
    cursor: pointer
    overflow: hidden
    width: 72px
    height: 72px

    img
      width: 100%
      height: 100%
      object-fit: cover
</style>
