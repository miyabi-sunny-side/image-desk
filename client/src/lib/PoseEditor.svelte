<script lang="ts">
  // Three.js 3D Pose Editor: dynamically imports Three.js viewport & map renderers, supports
  // FK/IK editing, camera controls, preset + BVH/VRMA motion scrubbing & frame extraction,
  // auxiliary tags with PromptField completion, and ControlNet map export.
  import { onDestroy, onMount, untrack } from "svelte";

  import {
    createPose,
    fetchModels3d,
    model3dFileUrl,
    updatePose,
    uploadControlImage,
    type Model3d,
    type Pose,
  } from "./api";
  import {
    loadVrmaClip,
    parseBvhText,
    PRESET_MOTIONS,
    sampleMotion,
    type MotionClip,
  } from "./pose/motion";
  import {
    BONE_NAMES,
    cameraDistance,
    createDefaultPose,
    setCameraDistance,
    validatePoseDocument,
    type BoneName,
    type PoseDocument,
  } from "./pose/schema";
  import type { IkLimb, PoseViewportController } from "./pose/skeleton";
  import PromptField from "./PromptField.svelte";

  let {
    initial = null,
    initialModelId = null,
    onsaved,
    onsend,
    oncancel,
  }: {
    initial?: Pose | null;
    initialModelId?: number | null;
    onsaved?: (pose: Pose) => void;
    onsend?: (pose: Pose) => void;
    oncancel: () => void;
  } = $props();

  const startPose = untrack(
    () =>
      validatePoseDocument(initial?.pose_json) ?? createDefaultPose("standing"),
  );

  let poseDoc = $state<PoseDocument>(startPose);
  let name = $state(untrack(() => initial?.name ?? ""));
  let reading = $state(untrack(() => initial?.reading ?? ""));
  let tags = $state(untrack(() => initial?.tags ?? ""));
  let outWidth = $state(832);
  let outHeight = $state(1216);
  let wantOpenpose = $state(true);
  let wantDepth = $state(true);
  let wantNormal = $state(false);
  let includeFace = $state(true);
  let includeHands = $state(true);

  let editMode = $state<"fk" | "ik">("fk");
  let selectedBone = $state<BoneName | null>("rightUpperArm");
  let ikLimb = $state<IkLimb>("rightHand");

  let camFov = $state(startPose.camera.fov);
  let camY = $state(startPose.camera.position[1]);
  let camDist = $state(Number(cameraDistance(startPose.camera).toFixed(2)));

  let clips = $state<MotionClip[]>([...PRESET_MOTIONS]);
  let activeClipId = $state(PRESET_MOTIONS[0].id);
  let playTime = $state(0);
  let playing = $state(false);
  let motionNotice = $state<string | null>(null);

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let controller: PoseViewportController | null = null;
  let webglUnavailable = $state(false);
  let saving = $state(false);
  let error = $state<string | null>(null);
  let availableModels = $state<Model3d[]>([]);
  let selectedModelId = $state<string>(
    untrack(() => {
      const id = initialModelId ?? startPose.actors[0]?.model_3d_id ?? null;
      return id === null ? "" : String(id);
    }),
  );

  let modelApplySeq = 0;

  function activeActorMeta(): {
    rig: "mannequin" | "vrm" | "custom";
    model_3d_id?: number;
  } {
    if (selectedModelId === "") {
      return { rig: "mannequin" };
    }
    const found = availableModels.find((m) => String(m.id) === selectedModelId);
    if (found !== undefined) {
      return {
        rig: found.format === "vrm" ? "vrm" : "custom",
        model_3d_id: found.id,
      };
    }
    const current = poseDoc.actors[0];
    if (current !== undefined && current.model_3d_id !== undefined) {
      return { rig: current.rig, model_3d_id: current.model_3d_id };
    }
    const parsed = Number(selectedModelId);
    return Number.isFinite(parsed)
      ? { rig: "custom", model_3d_id: parsed }
      : { rig: "mannequin" };
  }

  function withActiveActorMeta(doc: PoseDocument): PoseDocument {
    const first = doc.actors[0];
    if (first === undefined) return doc;
    const meta = activeActorMeta();
    const nextActor = {
      ...first,
      rig: meta.rig,
    };
    if (meta.model_3d_id !== undefined) {
      nextActor.model_3d_id = meta.model_3d_id;
    } else {
      delete nextActor.model_3d_id;
    }
    return {
      ...doc,
      actors: [nextActor, ...doc.actors.slice(1)],
    };
  }

  async function applySelectedModel(val: string) {
    const seq = ++modelApplySeq;
    selectedModelId = val;
    if (val === "") {
      controller?.clearCustomModel();
      if (poseDoc.actors[0] !== undefined) {
        poseDoc.actors[0].rig = "mannequin";
        delete poseDoc.actors[0].model_3d_id;
      }
      return;
    }
    const found = availableModels.find((m) => String(m.id) === val);
    if (found === undefined) return;
    if (poseDoc.actors[0] !== undefined) {
      poseDoc.actors[0].rig = found.format === "vrm" ? "vrm" : "custom";
      poseDoc.actors[0].model_3d_id = found.id;
    }
    if (controller === null) {
      return;
    }
    try {
      await controller.setCustomModel(
        model3dFileUrl(found.id),
        found.format,
        found.id,
      );
      if (seq !== modelApplySeq) {
        return;
      }
    } catch (e) {
      if (seq === modelApplySeq) {
        error = `3D モデルを読み込めませんでした: ${e instanceof Error ? e.message : String(e)}`;
      }
    }
  }

  const activeClip = $derived(
    clips.find((c) => c.id === activeClipId) ?? clips[0],
  );

  let playRaf = 0;
  let lastTick = 0;

  onMount(() => {
    let alive = true;
    const syncSelectedModelIfReady = () => {
      if (!alive || controller === null || selectedModelId === "") {
        return;
      }
      if (availableModels.some((m) => String(m.id) === selectedModelId)) {
        void applySelectedModel(selectedModelId);
      }
    };

    void fetchModels3d()
      .then((list) => {
        if (!alive) return;
        availableModels = list.filter((m) => m.state === "ready" && m.rigged);
        syncSelectedModelIfReady();
      })
      .catch(() => {});

    if (canvasEl === null) {
      return () => {
        alive = false;
      };
    }

    void import("./pose/skeleton")
      .then(({ createPoseViewport }) => {
        if (!alive || canvasEl === null) return;
        try {
          controller = createPoseViewport(canvasEl, poseDoc, {
            onChange: (next) => {
              poseDoc = withActiveActorMeta(next);
              camFov = Math.round(next.camera.fov);
              camY = Number(next.camera.position[1].toFixed(2));
              camDist = Number(cameraDistance(next.camera).toFixed(2));
            },
            onSelectBone: (bone) => {
              selectedBone = bone;
            },
          });
          syncSelectedModelIfReady();
        } catch {
          webglUnavailable = true;
        }
      })
      .catch(() => {
        webglUnavailable = true;
      });
    return () => {
      alive = false;
    };
  });

  onDestroy(() => {
    cancelAnimationFrame(playRaf);
    controller?.dispose();
    controller = null;
  });

  function applyDoc(next: PoseDocument) {
    const preserved = withActiveActorMeta(next);
    poseDoc = preserved;
    controller?.applyPose(preserved);
  }

  function applyCameraFov() {
    const cam = {
      position: [...poseDoc.camera.position] as [number, number, number],
      target: [...poseDoc.camera.target] as [number, number, number],
      fov: camFov,
    };
    poseDoc = { ...poseDoc, camera: cam };
    controller?.setCamera(cam);
  }

  function applyCameraHeight() {
    const cam = {
      position: [
        poseDoc.camera.position[0],
        camY,
        poseDoc.camera.position[2],
      ] as [number, number, number],
      target: [...poseDoc.camera.target] as [number, number, number],
      fov: camFov,
    };
    camDist = Number(cameraDistance(cam).toFixed(2));
    poseDoc = { ...poseDoc, camera: cam };
    controller?.setCamera(cam);
  }

  function applyCameraDistance() {
    const cam = setCameraDistance({ ...poseDoc.camera, fov: camFov }, camDist);
    camY = Number(cam.position[1].toFixed(2));
    poseDoc = { ...poseDoc, camera: cam };
    controller?.setCamera(cam);
  }

  function resetPose(preset: "standing" | "t-pose") {
    playing = false;
    const fresh = createDefaultPose(preset);
    applyDoc(fresh);
    camFov = fresh.camera.fov;
    camY = fresh.camera.position[1];
    camDist = Number(cameraDistance(fresh.camera).toFixed(2));
    controller?.setCamera(fresh.camera);
  }

  function switchMode(next: "fk" | "ik") {
    editMode = next;
    controller?.setMode(next, ikLimb);
  }

  function selectBone(bone: BoneName) {
    selectedBone = bone;
    if (editMode === "fk") {
      controller?.selectBone(bone);
    }
  }

  function selectIkLimb(limb: IkLimb) {
    ikLimb = limb;
    if (editMode === "ik") {
      controller?.setMode("ik", limb);
    }
  }

  function scrubTo(time: number) {
    playTime = time;
    const sampled = sampleMotion(activeClip, time, poseDoc.camera);
    applyDoc(sampled);
  }

  function togglePlay() {
    playing = !playing;
    if (!playing) {
      cancelAnimationFrame(playRaf);
      return;
    }
    lastTick = performance.now();
    const step = (now: number) => {
      if (!playing) return;
      const dt = (now - lastTick) / 1000;
      lastTick = now;
      const dur = Math.max(0.01, activeClip.duration);
      const next = (playTime + dt) % dur;
      scrubTo(next);
      playRaf = requestAnimationFrame(step);
    };
    playRaf = requestAnimationFrame(step);
  }

  function extractCurrentFrame() {
    playing = false;
    cancelAnimationFrame(playRaf);
    const extracted = sampleMotion(activeClip, playTime, poseDoc.camera);
    applyDoc(extracted);
    if (tags.trim() === "" && activeClip.suggestedTags !== "") {
      tags = activeClip.suggestedTags;
    }
    motionNotice = `${activeClip.name} の ${playTime.toFixed(2)}s をポーズとして切り出しました`;
  }

  async function onMotionFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file === undefined) return;
    motionNotice = null;
    try {
      let clip: MotionClip;
      if (file.name.toLowerCase().endsWith(".bvh")) {
        clip = parseBvhText(await file.text(), file.name);
      } else {
        clip = await loadVrmaClip(await file.arrayBuffer(), file.name);
      }
      clips = [...clips, clip];
      activeClipId = clip.id;
      playTime = 0;
      scrubTo(0);
      motionNotice = `${file.name} を読み込みました（${clip.duration.toFixed(2)}s）`;
    } catch (e) {
      error = `モーションを読み込めませんでした: ${e instanceof Error ? e.message : String(e)}`;
    }
  }

  async function persist(andSend: boolean) {
    if (saving) return;
    const trimmed = name.trim();
    if (trimmed === "") {
      error = "ポーズ名を入力してください";
      return;
    }
    error = null;
    saving = true;
    try {
      const latestDoc = withActiveActorMeta(controller?.readPose() ?? poseDoc);
      let openposeId = initial?.openpose_image ?? null;
      let depthId = initial?.depth_image ?? null;
      let normalId = initial?.normal_image ?? null;
      let previewId = initial?.preview_image ?? null;

      if (controller !== null) {
        const activeController = controller;
        const { renderPoseMaps } = await import("./pose/renderMaps");
        const rendered = await renderPoseMaps(
          activeController.rig,
          activeController.camera,
          outWidth,
          outHeight,
          {
            openpose: wantOpenpose,
            depth: wantDepth,
            normal: wantNormal,
            preview: true,
            includeFace,
            includeHands,
            customRoot: activeController.getCustomRoot(),
            beforeRender: () => activeController.updateBeforeRender(),
          },
        );
        if (rendered.openpose !== undefined) {
          openposeId = (await uploadControlImage(rendered.openpose)).id;
        }
        if (rendered.depth !== undefined) {
          depthId = (await uploadControlImage(rendered.depth)).id;
        }
        if (rendered.normal !== undefined) {
          normalId = (await uploadControlImage(rendered.normal)).id;
        }
        if (rendered.preview !== undefined) {
          previewId = (await uploadControlImage(rendered.preview)).id;
        }
      }

      const payload = {
        name: trimmed,
        reading: reading.trim(),
        pose_json: latestDoc,
        tags: tags.trim(),
        openpose_image: openposeId,
        depth_image: depthId,
        normal_image: normalId,
        preview_image: previewId,
      };
      const saved =
        initial !== null
          ? await updatePose(initial.id, payload)
          : await createPose(payload);
      onsaved?.(saved);
      if (andSend) {
        onsend?.(saved);
      }
    } catch (e) {
      error = `保存できませんでした: ${e instanceof Error ? e.message : String(e)}`;
    } finally {
      saving = false;
    }
  }
</script>

<div class="pose-editor">
  <div class="stage-col">
    <div class="stage-bar">
      <div class="mode-group" role="group" aria-label="編集モード">
        <button
          type="button"
          class="btn compact"
          aria-pressed={editMode === "fk"}
          onclick={() => switchMode("fk")}
        >
          FK 回転
        </button>
        <button
          type="button"
          class="btn compact"
          aria-pressed={editMode === "ik"}
          onclick={() => switchMode("ik")}
        >
          IK ドラッグ
        </button>
      </div>
      <div class="model-group" role="group" aria-label="3D モデル">
        <select
          class="compact"
          aria-label="3D モデル切替"
          data-pose-model-select
          value={selectedModelId}
          onchange={(e) => void applySelectedModel(e.currentTarget.value)}
        >
          <option value="">既定マネキン</option>
          {#each availableModels as m (m.id)}
            <option value={String(m.id)}
              >{m.name} ({m.format.toUpperCase()})</option
            >
          {/each}
        </select>
      </div>
      {#if editMode === "fk"}
        <select
          aria-label="操作するボーン"
          value={selectedBone ?? ""}
          onchange={(e) =>
            selectBone(
              (e.currentTarget as HTMLSelectElement).value as BoneName,
            )}
        >
          {#each BONE_NAMES as b (b)}
            <option value={b}>{b}</option>
          {/each}
        </select>
      {:else}
        <select
          aria-label="IK 対象部位"
          value={ikLimb}
          onchange={(e) =>
            selectIkLimb(
              (e.currentTarget as HTMLSelectElement).value as IkLimb,
            )}
        >
          <option value="rightHand">右手</option>
          <option value="leftHand">左手</option>
          <option value="rightFoot">右足</option>
          <option value="leftFoot">左足</option>
        </select>
      {/if}
      <button
        type="button"
        class="btn compact"
        onclick={() => resetPose("standing")}
      >
        立ちリセット
      </button>
      <button
        type="button"
        class="btn compact"
        onclick={() => resetPose("t-pose")}
      >
        Tポーズ
      </button>
    </div>

    <div class="viewport-wrap">
      {#if webglUnavailable}
        <div class="webgl-fallback" role="status">
          WebGL
          ビューポートを利用できません（ポーズデータとモーション切り出しはそのまま操作できます）。
        </div>
      {/if}
      <canvas
        bind:this={canvasEl}
        class="viewport-canvas"
        width="640"
        height="480"
      ></canvas>
      <div
        class="aspect-guide"
        aria-hidden="true"
        style:aspect-ratio={`${outWidth} / ${outHeight}`}
      ></div>
    </div>

    <div class="cam-row">
      <label class="cam-ctrl">
        <span>FOV {camFov}°</span>
        <input
          type="range"
          min="15"
          max="90"
          step="1"
          bind:value={camFov}
          oninput={applyCameraFov}
        />
      </label>
      <label class="cam-ctrl">
        <span>高さ {camY.toFixed(2)}m</span>
        <input
          type="range"
          min="0.2"
          max="2.5"
          step="0.05"
          bind:value={camY}
          oninput={applyCameraHeight}
        />
      </label>
      <label class="cam-ctrl">
        <span>距離 {camDist.toFixed(2)}m</span>
        <input
          type="range"
          min="0.8"
          max="6.0"
          step="0.1"
          bind:value={camDist}
          oninput={applyCameraDistance}
        />
      </label>
    </div>

    <section class="card timeline" aria-label="モーションタイムライン">
      <div class="timeline-head">
        <select
          aria-label="プリセットモーション"
          bind:value={activeClipId}
          onchange={() => {
            playTime = 0;
            scrubTo(0);
          }}
        >
          {#each clips as clip (clip.id)}
            <option value={clip.id}>{clip.name}</option>
          {/each}
        </select>
        <label class="btn compact file-btn">
          BVH / VRMA を読む
          <input
            type="file"
            accept=".bvh,.vrma"
            class="sr-only"
            onchange={onMotionFile}
          />
        </label>
        <button type="button" class="btn compact" onclick={togglePlay}>
          {playing ? "一時停止" : "再生"}
        </button>
        <button type="button" class="btn compact" onclick={extractCurrentFrame}>
          このフレームを切り出す
        </button>
      </div>
      <div class="scrub-row">
        <input
          type="range"
          aria-label="モーション時刻"
          min="0"
          max={Math.max(0.01, activeClip.duration)}
          step="0.01"
          value={playTime}
          oninput={(e) =>
            scrubTo(Number((e.currentTarget as HTMLInputElement).value))}
        />
        <span class="time-label">
          {playTime.toFixed(2)}s / {activeClip.duration.toFixed(2)}s
        </span>
      </div>
      {#if motionNotice !== null}
        <p class="notice" role="status">{motionNotice}</p>
      {/if}
    </section>
  </div>

  <div class="meta-col">
    <section class="card meta-card">
      <div class="field">
        <label class="label" for="pose-name">ポーズ名</label>
        <input
          id="pose-name"
          type="text"
          bind:value={name}
          placeholder="例: 見上げ立ち"
        />
      </div>

      <div class="field">
        <label class="label" for="pose-reading">読み</label>
        <input
          id="pose-reading"
          type="text"
          bind:value={reading}
          placeholder="例: みあげたち"
        />
      </div>

      <PromptField
        id="pose-tags"
        label="補助タグ（SDXL 実行時に自動付与）"
        rows={3}
        bind:value={tags}
      />

      <div class="pair">
        <div class="field">
          <label class="label" for="pose-w">出力幅</label>
          <input
            id="pose-w"
            type="number"
            min="256"
            max="2048"
            step="16"
            bind:value={outWidth}
          />
        </div>
        <div class="field">
          <label class="label" for="pose-h">出力高さ</label>
          <input
            id="pose-h"
            type="number"
            min="256"
            max="2048"
            step="16"
            bind:value={outHeight}
          />
        </div>
      </div>

      <fieldset class="checks">
        <legend>出力マップ</legend>
        <label
          ><input type="checkbox" bind:checked={wantOpenpose} /> OpenPose</label
        >
        <label><input type="checkbox" bind:checked={wantDepth} /> Depth</label>
        <label><input type="checkbox" bind:checked={wantNormal} /> Normal</label
        >
        <label
          ><input type="checkbox" bind:checked={includeFace} /> 顔キーポイント</label
        >
        <label
          ><input type="checkbox" bind:checked={includeHands} /> 手キーポイント</label
        >
      </fieldset>

      {#if error !== null}
        <p class="error" role="alert">{error}</p>
      {/if}

      <div class="actions">
        <button type="button" class="btn" onclick={oncancel}>戻る</button>
        <button
          type="button"
          class="btn"
          disabled={saving}
          onclick={() => void persist(false)}
        >
          保存
        </button>
        <button
          type="button"
          class="btn primary"
          disabled={saving}
          aria-busy={saving}
          onclick={() => void persist(true)}
        >
          {#if saving}<span class="spinner" aria-hidden="true"></span>{/if}
          ガチャの ControlNet へ送る
        </button>
      </div>
    </section>
  </div>
</div>

<style lang="sass">
  .pose-editor
    display: grid
    grid-template-columns: minmax(0, 1fr) 360px
    gap: var(--sp-4)
    align-items: start

    @media (max-width: 1023px)
      grid-template-columns: minmax(0, 1fr)

  .stage-col, .meta-col
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

  .stage-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .mode-group, .model-group
    display: inline-flex
    align-items: center
    gap: var(--sp-1)

  .mode-group button[aria-pressed="true"]
    border-color: var(--c-accent)
    background: var(--c-accent-subtle)
    color: var(--c-accent-text)

  .viewport-wrap
    position: relative
    width: 100%
    aspect-ratio: 4 / 3
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    overflow: hidden
    background: var(--c-wash-base)

  .viewport-canvas
    width: 100%
    height: 100%
    display: block

  .aspect-guide
    position: absolute
    inset: 8px
    margin: auto
    max-width: calc(100% - 16px)
    max-height: calc(100% - 16px)
    border: 1px dashed var(--c-accent)
    pointer-events: none
    opacity: 0.6

  .webgl-fallback
    position: absolute
    inset: 0
    display: flex
    align-items: center
    justify-content: center
    padding: var(--sp-4)
    text-align: center
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .cam-row
    display: grid
    grid-template-columns: repeat(3, minmax(0, 1fr))
    gap: var(--sp-2)

  .cam-ctrl
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    font-size: var(--fs-xs)
    color: var(--c-muted)

  .timeline-head
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .scrub-row
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin-top: var(--sp-2)

    input[type="range"]
      flex: 1 1 auto

  .time-label
    font-size: var(--fs-xs)
    color: var(--c-muted)
    white-space: nowrap

  .notice
    margin: var(--sp-2) 0 0
    color: var(--c-accent-text)
    font-size: var(--fs-sm)

  .meta-card
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-sm)
    color: var(--c-muted)

  .pair
    display: grid
    grid-template-columns: repeat(2, minmax(0, 1fr))
    gap: var(--sp-2)

  input[type="text"], input[type="number"], select
    min-height: 40px
    padding: var(--sp-1) var(--sp-2)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  .checks
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin: 0
    padding: var(--sp-2)
    border: 1px solid var(--c-border-subtle)
    border-radius: var(--radius-sm)
    font-size: var(--fs-sm)

    legend
      padding: 0 var(--sp-1)
      color: var(--c-muted)
      font-size: var(--fs-xs)

    label
      display: inline-flex
      align-items: center
      gap: var(--sp-1)

  .file-btn
    position: relative
    cursor: pointer

  .sr-only
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip: rect(0, 0, 0, 0)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .actions
    display: flex
    flex-wrap: wrap
    justify-content: flex-end
    gap: var(--sp-2)
</style>
