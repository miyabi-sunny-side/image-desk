<script lang="ts">
  // 3D Pose management screen (`/poses`): list/search saved poses, drag-and-drop external
  // PNG/ZIP import, create/edit poses with the Three.js PoseEditor, and send to Gacha ControlNet.
  import { onMount } from "svelte";

  import {
    controlImageUrl,
    deletePose,
    fetchPoses,
    importPoseFiles,
    type Pose,
  } from "./api";
  import { form } from "./draft.svelte";
  import PoseEditor from "./PoseEditor.svelte";
  import { go } from "./router.svelte";

  let poses = $state<Pose[]>([]);
  let query = $state("");
  let loading = $state(true);
  let error = $state<string | null>(null);
  let importing = $state(false);
  let importError = $state<string | null>(null);
  let editing = $state<{ mode: "new" } | { mode: "edit"; pose: Pose } | null>(
    null,
  );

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

  onMount(() => {
    void load();
  });

  function sendToGacha(pose: Pose) {
    form.applyPose(pose);
    go("gacha");
  }

  async function removePose(pose: Pose) {
    error = null;
    try {
      await deletePose(pose.id);
      poses = poses.filter((p) => p.id !== pose.id);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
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

<div class="poses-screen">
  <header class="head-bar">
    <h1>ポーズ</h1>
    {#if editing === null}
      <input
        type="search"
        class="search"
        placeholder="名前・読み・タグで絞り込み"
        aria-label="ポーズを検索"
        bind:value={query}
        oninput={() => void load()}
      />
      <button
        type="button"
        class="btn primary"
        onclick={() => (editing = { mode: "new" })}
      >
        新しく 3D ポーズを作る
      </button>
    {/if}
  </header>

  {#if editing !== null}
    <PoseEditor
      initial={editing.mode === "edit" ? editing.pose : null}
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
      <label class="btn small file-btn">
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
                class="btn small"
                onclick={() => (editing = { mode: "edit", pose })}
              >
                編集
              </button>
              <button
                type="button"
                class="btn small accent-outline"
                onclick={() => sendToGacha(pose)}
              >
                ガチャへ送る
              </button>
              <button
                type="button"
                class="btn small danger"
                onclick={() => void removePose(pose)}
              >
                削除
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>

<style lang="sass">
  .poses-screen
    display: flex
    flex-direction: column
    gap: var(--sp-4)
    width: 100%

  .head-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-3)

    h1
      margin: 0
      font-size: var(--fs-lg)

  .search
    flex: 1 1 200px
    min-height: 40px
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

  .accent-outline
    border-color: var(--c-accent)
    color: var(--c-accent-text)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
