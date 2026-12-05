<script lang="ts">
  // 3D character model management screen (`/models-3d`): list/filter registered 3D models,
  // import `.glb` / `.fbx` / `.vrm`, generate via TRELLIS.2 / Hunyuan3D + UniRig /
  // Make-It-Animatable auto-rigging, re-rig, link character, download, delete, or open in PoseEditor.
  import { onMount, tick, untrack } from "svelte";

  import {
    deleteModel3d,
    fetchCharacters,
    fetchFinals,
    fetchModels3d,
    fetchTurnarounds,
    finalSmall,
    generateModel3d,
    importModel3d,
    model3dFileUrl,
    model3dPreviewUrl,
    rigModel3d,
    turnaroundFrameUrl,
    updateModel3d,
    type Character,
    type Final,
    type Model3d,
    type Turnaround,
  } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import { feed } from "./feed.svelte";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import {
    openPoseEditorWithModel,
    router,
    setModels3dCharacterFilter,
  } from "./router.svelte";
  import { toolUnavailableReason } from "./tools";

  const POLL_MS = 2000;

  let title = $state<HTMLElement | undefined>();
  let list = $state<Model3d[]>([]);
  let characters = $state<Character[]>([]);
  let filterCharacter = $state<string>(
    router.models3dCharacterId === null
      ? ""
      : String(router.models3dCharacterId),
  );
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let importing = $state(false);
  let busyId = $state<number | null>(null);
  let previewFallback = $state<Record<number, "source" | "empty">>({});
  let fetchSeq = 0;

  // Generation modal state
  let creating = $state(false);
  let genName = $state("");
  let genReading = $state("");
  let genCharacterId = $state<string>("");
  let genInputMode = $state<"picture" | "turnaround">("picture");
  let genPictureId = $state<number | null>(null);
  let genTurnaroundId = $state<number | null>(null);
  let genMeshBackend = $state<"trellis2" | "hunyuan3d">("trellis2");
  let genRigBackend = $state<"none" | "unirig" | "make-it-animatable">("none");
  let shelfFinals = $state<Final[]>([]);
  let turnarounds = $state<Turnaround[]>([]);
  let submitting = $state(false);

  // Re-rigging modal state
  let rerigging = $state<Model3d | null>(null);
  let rerigBackend = $state<"unirig" | "make-it-animatable">("unirig");

  // Delete confirmation modal state
  let deleting = $state<Model3d | null>(null);

  const trellisUnavailable = $derived(
    toolUnavailableReason(models.tools, "trellis2"),
  );
  const hunyuanUnavailable = $derived(
    toolUnavailableReason(models.tools, "hunyuan3d"),
  );
  const unirigUnavailable = $derived(
    toolUnavailableReason(models.tools, "unirig"),
  );
  const miaUnavailable = $derived(
    toolUnavailableReason(models.tools, "make-it-animatable"),
  );

  const selectedMeshUnavailable = $derived(
    genMeshBackend === "trellis2" ? trellisUnavailable : hunyuanUnavailable,
  );
  const selectedRigUnavailable = $derived(
    genRigBackend === "none"
      ? null
      : genRigBackend === "unirig"
        ? unirigUnavailable
        : miaUnavailable,
  );
  const hasActive = $derived(
    list.some(
      (m) =>
        m.state === "waiting" || m.state === "meshing" || m.state === "rigging",
    ),
  );

  function applyList(next: Model3d[]) {
    const prevStates = new Map(list.map((m) => [m.id, m.state]));
    let nextFallback: Record<number, "source" | "empty"> | null = null;
    for (const item of next) {
      const prev = prevStates.get(item.id);
      if (
        (prev === "waiting" || prev === "meshing") &&
        (item.state === "rigging" || item.state === "ready") &&
        previewFallback[item.id] !== undefined
      ) {
        nextFallback ??= { ...previewFallback };
        delete nextFallback[item.id];
      }
    }
    if (nextFallback !== null) {
      previewFallback = nextFallback;
    }
    list = next;
  }

  async function load() {
    const seq = ++fetchSeq;
    loading = true;
    error = null;
    try {
      const charId =
        filterCharacter === "" ? undefined : Number(filterCharacter);
      const [mList, cList] = await Promise.all([
        fetchModels3d(charId),
        fetchCharacters().catch(() => [] as Character[]),
      ]);
      if (seq !== fetchSeq) return;
      applyList(mList);
      characters = cList;
    } catch (e) {
      if (seq !== fetchSeq) return;
      error = e instanceof Error ? e.message : String(e);
    } finally {
      if (seq === fetchSeq) {
        loading = false;
      }
    }
  }

  async function refresh() {
    const seq = ++fetchSeq;
    try {
      const charId =
        filterCharacter === "" ? undefined : Number(filterCharacter);
      const mList = await fetchModels3d(charId);
      if (seq !== fetchSeq) return;
      applyList(mList);
      loading = false;
    } catch {
      // Transient background refresh failures are retried on the next tick or queue update.
    }
  }

  function onFilterChange() {
    const charId = filterCharacter === "" ? null : Number(filterCharacter);
    setModels3dCharacterFilter(charId);
    void load();
  }

  $effect(() => {
    title?.focus({ preventScroll: true });
  });

  onMount(() => {
    void load();
  });

  // Sync character filter when router query changes (e.g. Back/Forward or navigation from Characters).
  $effect(() => {
    const fromRouter =
      router.models3dCharacterId === null
        ? ""
        : String(router.models3dCharacterId);
    untrack(() => {
      if (fromRouter !== filterCharacter) {
        filterCharacter = fromRouter;
        void load();
      }
    });
  });

  // Refresh immediately when the queue long-poll reports a new server-side change.
  let lastReads = feed.reads;
  $effect(() => {
    const reads = feed.reads;
    untrack(() => {
      if (reads !== lastReads) {
        lastReads = reads;
        void refresh();
      }
    });
  });

  // Poll while any 3D model job is waiting, meshing, or rigging; stop automatically when settled.
  $effect(() => {
    if (!hasActive) {
      return;
    }
    const timer = setInterval(() => {
      void refresh();
    }, POLL_MS);
    return () => clearInterval(timer);
  });

  function canRerig(item: Model3d): boolean {
    if (
      item.state === "waiting" ||
      item.state === "meshing" ||
      item.state === "rigging"
    ) {
      return false;
    }
    if (item.has_raw !== undefined) {
      return item.has_raw;
    }
    return item.mesh_backend !== "import" || !item.rigged;
  }

  function previewSrc(item: Model3d): string {
    if (previewFallback[item.id] === "source") {
      if (item.source_picture !== null) {
        return finalSmall(item.source_picture);
      }
      if (item.source_turnaround !== null) {
        return turnaroundFrameUrl(item.source_turnaround, 0);
      }
    }
    return model3dPreviewUrl(item.id);
  }

  function onPreviewError(item: Model3d) {
    const cur = previewFallback[item.id];
    if (
      cur === undefined &&
      (item.source_picture !== null || item.source_turnaround !== null)
    ) {
      previewFallback = { ...previewFallback, [item.id]: "source" };
    } else if (cur !== "empty") {
      previewFallback = { ...previewFallback, [item.id]: "empty" };
    }
  }

  async function openCreateModal() {
    creating = true;
    error = null;
    notice = null;
    genName = "";
    genReading = "";
    genCharacterId = filterCharacter;
    if (trellisUnavailable !== null && hunyuanUnavailable === null) {
      genMeshBackend = "hunyuan3d";
    }
    if (unirigUnavailable === null) {
      genRigBackend = "unirig";
    } else if (miaUnavailable === null) {
      genRigBackend = "make-it-animatable";
    } else {
      genRigBackend = "none";
    }
    try {
      const [finals, tas] = await Promise.all([
        fetchFinals(null, 30).catch(() => [] as Final[]),
        fetchTurnarounds().catch(() => [] as Turnaround[]),
      ]);
      shelfFinals = finals.filter((f) => f.state === "done");
      turnarounds = tas.filter(
        (t) => t.state === "done" && t.frames.length > 0,
      );
      genPictureId = shelfFinals[0]?.id ?? null;
      genTurnaroundId = turnarounds[0]?.id ?? null;
    } catch {
      // keep empty lists
    }
  }

  async function submitGenerate(event: Event) {
    event.preventDefault();
    if (submitting) return;
    const trimmed = genName.trim();
    if (trimmed === "") {
      error = "モデル名を入力してください";
      return;
    }
    const picture =
      genInputMode === "picture" ? (genPictureId ?? undefined) : undefined;
    const turnaround_id =
      genInputMode === "turnaround"
        ? (genTurnaroundId ?? undefined)
        : undefined;
    if (picture === undefined && turnaround_id === undefined) {
      error = "入力画像またはターンアラウンドを選択してください";
      return;
    }
    submitting = true;
    error = null;
    try {
      const created = await generateModel3d({
        name: trimmed,
        reading: genReading.trim() || undefined,
        character_id: genCharacterId === "" ? null : Number(genCharacterId),
        picture,
        turnaround_id,
        mesh_backend: genMeshBackend,
        rig_backend: genRigBackend,
      });
      list = [created, ...list];
      creating = false;
      notice = `3D モデル「${created.name}」の生成を開始しました。`;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      submitting = false;
    }
  }

  async function onImportFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    importing = true;
    error = null;
    notice = null;
    try {
      const created = await importModel3d(file);
      list = [created, ...list.filter((m) => m.id !== created.id)];
      notice = `3D モデル「${created.name}」を取り込みました。`;
    } catch (e) {
      error = `取り込めませんでした: ${e instanceof Error ? e.message : String(e)}`;
    } finally {
      importing = false;
    }
  }

  async function changeCharacter(model: Model3d, value: string) {
    busyId = model.id;
    error = null;
    try {
      const updated = await updateModel3d(model.id, {
        character_id: value === "" ? null : Number(value),
      });
      list = list.map((m) => (m.id === updated.id ? updated : m));
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busyId = null;
    }
  }

  async function submitRerig() {
    if (rerigging === null) return;
    busyId = rerigging.id;
    error = null;
    try {
      const updated = await rigModel3d(rerigging.id, rerigBackend);
      list = list.map((m) => (m.id === updated.id ? updated : m));
      notice = `「${updated.name}」の再リギング（${rerigBackend}）を開始しました。`;
      rerigging = null;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busyId = null;
    }
  }

  async function confirmDelete() {
    if (deleting === null) return;
    const target = deleting;
    deleting = null;
    busyId = target.id;
    error = null;
    try {
      await deleteModel3d(target.id);
      list = list.filter((m) => m.id !== target.id);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busyId = null;
    }
  }

  function characterName(id: number | null): string {
    if (id === null) return "未紐づけ";
    return characters.find((c) => c.id === id)?.name ?? `キャラ #${id}`;
  }

  function stateLabel(state: string): string {
    switch (state) {
      case "waiting":
        return "待機中";
      case "meshing":
        return "メッシュ生成中";
      case "rigging":
        return "リギング中";
      case "ready":
        return "利用可能";
      case "failed":
        return "失敗";
      case "cancelled":
        return "中止";
      default:
        return state;
    }
  }
</script>

<div class="screen models3d-screen" data-screen="models3d">
  <div class="screen-bar">
    <h1 tabindex="-1" bind:this={title}>3D モデル</h1>
    <select
      class="compact"
      aria-label="キャラクターで絞り込み"
      bind:value={filterCharacter}
      onchange={onFilterChange}
    >
      <option value="">すべてのキャラクター</option>
      {#each characters as char (char.id)}
        <option value={String(char.id)}>{char.name}</option>
      {/each}
    </select>
    <div class="end">
      <label class="btn compact file-btn">
        {importing ? "取り込み中…" : ".glb / .fbx / .vrm を取り込む"}
        <input
          type="file"
          accept=".glb,.fbx,.vrm"
          class="sr-only"
          disabled={importing}
          onchange={(e) => void onImportFile(e)}
        />
      </label>
      <button
        type="button"
        class="btn primary compact"
        data-open-create-3d
        onclick={() => void openCreateModal()}
      >
        画像/ターンアラウンドから作成
      </button>
    </div>
  </div>

  {#if notice !== null}
    <p class="notice" role="status">{notice}</p>
  {/if}
  {#if error !== null && !creating && rerigging === null}
    <p class="msg error" role="alert">
      {error}
      <button class="btn compact" type="button" onclick={() => void load()}>
        再試行
      </button>
    </p>
  {/if}

  {#if creating}
    <Modal
      title="画像 / ターンアラウンドから 3D モデルを作成"
      size="wide"
      onclose={() => {
        creating = false;
        void tick().then(() =>
          document.querySelector<HTMLElement>("[data-open-create-3d]")?.focus(),
        );
      }}
    >
      <form
        id="create-model3d-form"
        class="create-form"
        onsubmit={(e) => void submitGenerate(e)}
      >
        {#if error !== null}
          <p class="msg error" role="alert">{error}</p>
        {/if}
        <div class="row">
          <label>
            モデル名
            <input
              type="text"
              required
              data-autofocus
              bind:value={genName}
              placeholder="例: キャラA 3D"
            />
          </label>
          <label>
            読み（任意）
            <input
              type="text"
              bind:value={genReading}
              placeholder="きゃらえー"
            />
          </label>
          <label>
            紐づけキャラクター（任意）
            <select bind:value={genCharacterId}>
              <option value="">なし</option>
              {#each characters as char (char.id)}
                <option value={String(char.id)}>{char.name}</option>
              {/each}
            </select>
          </label>
        </div>

        <fieldset class="choice-group">
          <legend>入力ソース</legend>
          <label>
            <input
              type="radio"
              name="input-mode"
              value="picture"
              bind:group={genInputMode}
            />
            棚画像 1 枚
          </label>
          <label>
            <input
              type="radio"
              name="input-mode"
              value="turnaround"
              bind:group={genInputMode}
            />
            作成済み 360 度ターンアラウンド（マルチビュー）
          </label>
        </fieldset>

        {#if genInputMode === "picture"}
          {#if shelfFinals.length === 0}
            <p class="hint">棚に完了済みの画像がありません。</p>
          {:else}
            <div class="picker-strip">
              {#each shelfFinals as pic (pic.id)}
                <button
                  type="button"
                  class="pick-thumb"
                  class:active={genPictureId === pic.id}
                  onclick={() => (genPictureId = pic.id)}
                >
                  <img src={finalSmall(pic.id)} alt="棚画像 #{pic.id}" />
                </button>
              {/each}
            </div>
          {/if}
        {:else if turnarounds.length === 0}
          <p class="hint">完了済みのターンアラウンドがありません。</p>
        {:else}
          <select
            aria-label="ターンアラウンド選択"
            bind:value={genTurnaroundId}
          >
            {#each turnarounds as ta (ta.id)}
              <option value={ta.id}>
                ターンアラウンド #{ta.id}（{ta.frames
                  .length}フレーム{ta.vggt_cameras_file !== null
                  ? "・VGGT カメラ付き"
                  : ""}）
              </option>
            {/each}
          </select>
        {/if}

        <fieldset class="choice-group">
          <legend>メッシュ生成方式</legend>
          <label class:disabled={trellisUnavailable !== null}>
            <input
              type="radio"
              name="mesh-backend"
              value="trellis2"
              disabled={trellisUnavailable !== null}
              bind:group={genMeshBackend}
            />
            TRELLIS.2
            {#if trellisUnavailable !== null}
              <span class="hint">（{trellisUnavailable}）</span>
            {/if}
          </label>
          <label class:disabled={hunyuanUnavailable !== null}>
            <input
              type="radio"
              name="mesh-backend"
              value="hunyuan3d"
              disabled={hunyuanUnavailable !== null}
              bind:group={genMeshBackend}
            />
            Hunyuan3D
            {#if hunyuanUnavailable !== null}
              <span class="hint">（{hunyuanUnavailable}）</span>
            {/if}
          </label>
        </fieldset>

        <fieldset class="choice-group">
          <legend>自動リギング方式</legend>
          <label>
            <input
              type="radio"
              name="rig-backend"
              value="none"
              bind:group={genRigBackend}
            />
            リギングなし（メッシュのみ生成）
          </label>
          <label class:disabled={unirigUnavailable !== null}>
            <input
              type="radio"
              name="rig-backend"
              value="unirig"
              disabled={unirigUnavailable !== null}
              bind:group={genRigBackend}
            />
            UniRig（アニメ調・デフォルメ頭身含む汎用骨格）
            {#if unirigUnavailable !== null}
              <span class="hint">（{unirigUnavailable}）</span>
            {/if}
          </label>
          <label class:disabled={miaUnavailable !== null}>
            <input
              type="radio"
              name="rig-backend"
              value="make-it-animatable"
              disabled={miaUnavailable !== null}
              bind:group={genRigBackend}
            />
            Make-It-Animatable（高速 Mixamo 互換ボーン）
            {#if miaUnavailable !== null}
              <span class="hint">（{miaUnavailable}）</span>
            {/if}
          </label>
        </fieldset>
      </form>
      {#snippet footer()}
        <button
          type="button"
          class="btn"
          onclick={() => {
            creating = false;
            void tick().then(() =>
              document
                .querySelector<HTMLElement>("[data-open-create-3d]")
                ?.focus(),
            );
          }}
        >
          キャンセル
        </button>
        <button
          type="submit"
          form="create-model3d-form"
          class="btn primary"
          data-submit-generate-3d
          disabled={submitting ||
            selectedMeshUnavailable !== null ||
            selectedRigUnavailable !== null}
        >
          {submitting ? "送信中…" : "3D モデルを生成"}
        </button>
      {/snippet}
    </Modal>
  {/if}

  {#if rerigging !== null}
    {@const target = rerigging}
    <Modal
      title="別方式でリギングし直す"
      onclose={() => {
        const id = target.id;
        rerigging = null;
        void tick().then(() =>
          document
            .querySelector<HTMLElement>(
              `[data-model3d-id="${id}"] [data-rerig-model]`,
            )
            ?.focus(),
        );
      }}
    >
      <div class="create-form">
        <p class="msg">「{target.name}」を別方式でリギングし直します。</p>
        {#if error !== null}
          <p class="msg error" role="alert">{error}</p>
        {/if}
        <fieldset class="choice-group">
          <legend>自動リギング方式</legend>
          <label class:disabled={unirigUnavailable !== null}>
            <input
              type="radio"
              name="rerig-backend"
              value="unirig"
              disabled={unirigUnavailable !== null}
              bind:group={rerigBackend}
            />
            UniRig
          </label>
          <label class:disabled={miaUnavailable !== null}>
            <input
              type="radio"
              name="rerig-backend"
              value="make-it-animatable"
              disabled={miaUnavailable !== null}
              bind:group={rerigBackend}
            />
            Make-It-Animatable
          </label>
        </fieldset>
      </div>
      {#snippet footer()}
        <button
          type="button"
          class="btn"
          onclick={() => {
            const id = target.id;
            rerigging = null;
            void tick().then(() =>
              document
                .querySelector<HTMLElement>(
                  `[data-model3d-id="${id}"] [data-rerig-model]`,
                )
                ?.focus(),
            );
          }}
        >
          キャンセル
        </button>
        <button
          type="button"
          class="btn primary"
          data-confirm-rerig
          disabled={(rerigBackend === "unirig"
            ? unirigUnavailable
            : miaUnavailable) !== null}
          onclick={() => void submitRerig()}
        >
          再リギングを実行
        </button>
      {/snippet}
    </Modal>
  {/if}

  {#if deleting !== null}
    <ConfirmModal
      title="3D モデルを削除"
      message="「{deleting.name}」を削除します。保存されたメッシュ・リグファイルも削除されます。"
      action="削除する"
      onconfirm={() => void confirmDelete()}
      onclose={() => (deleting = null)}
    />
  {/if}

  {#if loading}
    <p class="state">読み込み中…</p>
  {:else if list.length === 0}
    <p class="state">
      登録済みの 3D モデルはまだありません。`.glb` / `.fbx` / `.vrm`
      を取り込むか、画像/ターンアラウンドから作成できます。
    </p>
  {:else}
    <ul class="model-list">
      {#each list as item (item.id)}
        <li class="card model-item" data-model3d-id={item.id}>
          <div class="item-left">
            {#if (item.source_picture !== null || item.source_turnaround !== null) && previewFallback[item.id] !== "empty"}
              <img
                class="thumb"
                src={previewSrc(item)}
                alt={item.name}
                onerror={() => onPreviewError(item)}
              />
            {:else}
              <div class="thumb empty">{item.format.toUpperCase()}</div>
            {/if}
            <div class="info">
              <p class="name">{item.name}</p>
              <p class="badges">
                <span class="badge">{stateLabel(item.state)}</span>
                <span class="badge">{item.format.toUpperCase()}</span>
                <span class="badge">mesh: {item.mesh_backend}</span>
                <span class="badge">rig: {item.rig_backend}</span>
                <span class="badge">{item.rigged ? "リグ済み" : "未リグ"}</span>
                <span class="badge">{characterName(item.character_id)}</span>
              </p>
              {#if item.error !== null}
                <p class="error">{item.error}</p>
              {/if}
            </div>
          </div>

          <div class="item-actions">
            <select
              class="compact"
              aria-label="{item.name}のキャラクター紐づけ"
              value={item.character_id === null
                ? ""
                : String(item.character_id)}
              disabled={busyId === item.id}
              onchange={(e) =>
                void changeCharacter(item, e.currentTarget.value)}
            >
              <option value="">キャラ未紐づけ</option>
              {#each characters as char (char.id)}
                <option value={String(char.id)}>{char.name}</option>
              {/each}
            </select>
            <button
              type="button"
              class="btn compact accent"
              data-open-in-pose-editor
              disabled={item.state !== "ready" || !item.rigged}
              onclick={() => openPoseEditorWithModel(item.id)}
            >
              ポーズエディタで開く
            </button>
            {#if canRerig(item)}
              <button
                type="button"
                class="btn compact"
                data-rerig-model
                disabled={busyId === item.id ||
                  (unirigUnavailable !== null && miaUnavailable !== null)}
                onclick={() => {
                  rerigging = item;
                  rerigBackend =
                    item.rig_backend === "unirig" && miaUnavailable === null
                      ? "make-it-animatable"
                      : "unirig";
                }}
              >
                別方式でリギングし直す
              </button>
            {/if}
            <a
              class="btn compact"
              href={model3dFileUrl(item.id)}
              download={`${item.name}.${item.format}`}
            >
              ダウンロード
            </a>
            <button
              type="button"
              class="btn compact danger"
              data-delete-model3d
              disabled={busyId === item.id}
              onclick={() => (deleting = item)}
            >
              削除
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style lang="sass">
  .screen-bar > .end
    flex-wrap: wrap

  .file-btn
    position: relative
    cursor: pointer

  .sr-only
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip: rect(0, 0, 0, 0)

  .create-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)

    input[type="text"], select
      min-height: 44px
      padding: var(--sp-2) var(--sp-3)
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-sm)
      background: var(--c-input)
      color: var(--c-on-surface)
      font: inherit

  .row
    display: flex
    flex-wrap: wrap
    gap: var(--sp-3)

    label
      display: flex
      flex-direction: column
      gap: 4px
      font-size: var(--fs-sm)
      flex: 1 1 180px

  .choice-group
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    padding: var(--sp-2) var(--sp-3)

    legend
      font-size: var(--fs-sm)
      font-weight: 600

    label
      display: flex
      align-items: center
      gap: var(--sp-2)
      font-size: var(--fs-sm)

      &.disabled
        opacity: 0.65

  .picker-strip
    display: flex
    gap: var(--sp-1)
    overflow-x: auto

  .pick-thumb
    width: 60px
    height: 60px
    flex: 0 0 60px
    padding: 0
    border: 2px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: transparent
    cursor: pointer
    overflow: hidden

    &.active
      border-color: var(--c-accent)

    img
      width: 100%
      height: 100%
      object-fit: cover

  .model-list
    list-style: none
    margin: 0
    padding: 0
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .model-item
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)

  .item-left
    display: flex
    align-items: center
    gap: var(--sp-3)
    flex: 1 1 260px
    min-width: 0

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
      font-size: var(--fs-xs)
      color: var(--c-muted)

  .info
    display: flex
    flex-direction: column
    gap: 4px
    min-width: 0

  .name, .badges, .error, .hint, .notice
    margin: 0

  .name
    font-weight: 600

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

  .item-actions
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .hint
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .notice
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    font-size: var(--fs-sm)
</style>
