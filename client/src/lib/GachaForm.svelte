<script lang="ts">
  import { tick, untrack } from "svelte";

  import { fetchPose, fetchPoses, type Lora, type Pose } from "./api";
  import { scrollCues } from "./cues";
  import { form } from "./draft.svelte";
  import { write } from "./editing";
  import { SHAPES, shapeOf } from "./form";
  import Icon from "./Icon.svelte";
  import LoraChips from "./LoraChips.svelte";
  import LoraPicker from "./LoraPicker.svelte";
  import ModelPicker from "./ModelPicker.svelte";
  import { models, supportsLoras } from "./models.svelte";
  import { fields, type FieldId } from "./fields.svelte";
  import { converting } from "./convert.svelte";
  import ControlNetPanel from "./ControlNetPanel.svelte";
  import Modal from "./Modal.svelte";
  import PresetPicker from "./PresetPicker.svelte";
  import { togglePreset } from "./presets";
  import {
    insertTriggers,
    loraTriggers,
    lorasIn,
    removedLora,
    setLoraStrength,
    upsertLora,
  } from "./prompting";
  import PromptField from "./PromptField.svelte";
  import PromptTools from "./PromptTools.svelte";
  import SentPreview from "./SentPreview.svelte";

  let presetsOpen = $state(false);
  let lorasOpen = $state(false);
  let samplingOpen = $state(
    form.draft.steps !== null || form.draft.cfg !== null,
  );
  $effect(() => {
    if (form.errors.steps !== undefined || form.errors.cfg !== undefined) {
      samplingOpen = true;
    }
  });
  let posesOpen = $state(false);
  let savedPoses = $state<Pose[]>([]);
  let linkedPose = $state<Pose | null>(null);

  $effect(() => {
    const pid = form.draft.pose_id;
    if (pid === null) {
      linkedPose = null;
      return;
    }
    let alive = true;
    void fetchPose(pid)
      .then((pose) => {
        if (alive) linkedPose = pose;
      })
      .catch(() => {
        if (alive) linkedPose = null;
      });
    return () => {
      alive = false;
    };
  });

  async function openPosePicker() {
    posesOpen = true;
    try {
      savedPoses = await fetchPoses();
    } catch {
      savedPoses = [];
    }
  }

  function pickSavedPose(pose: Pose) {
    form.applyPose(pose);
    linkedPose = pose;
    posesOpen = false;
  }

  const family = $derived(
    models.list.find((one) => one.id === models.chosen)?.family ?? null,
  );
  const supportsLora = $derived(supportsLoras(family));
  const loraCount = $derived(lorasIn(form.draft.positive).size);

  function rewritePositive(next: string) {
    const field = fields.element("positive");
    if (field === null || field.value === next) {
      return;
    }
    const active = document.activeElement as HTMLElement | null;
    write(field, {
      from: 0,
      to: field.value.length,
      insert: next,
      caret: next.length,
    });
    active?.focus({ preventScroll: true });
  }

  function applyLoraAdd(lora: Lora) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    rewritePositive(
      upsertLora(field.value, lora.name, lora.strength, loraTriggers(lora)),
    );
  }

  function applyLoraRemove(
    name: string,
    words: readonly string[],
    restoreActive = true,
  ) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    const edit = removedLora(field.value, name, words);
    if (edit === null) {
      return;
    }
    const active = document.activeElement as HTMLElement | null;
    write(field, edit);
    if (restoreActive && active?.isConnected === true) {
      active.focus({ preventScroll: true });
    }
  }

  function applyLoraStrength(name: string, strength: number) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    rewritePositive(setLoraStrength(field.value, name, strength));
  }

  function applyLoraTriggers(words: readonly string[]) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    rewritePositive(insertTriggers(field.value, words));
  }

  function closeLoras() {
    lorasOpen = false;
    void tick().then(() =>
      document
        .querySelector<HTMLElement>(".gacha-form [data-loras-open]")
        ?.focus(),
    );
  }

  function applyPreset(body: string) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    const edit = togglePreset(field.value, body);
    if (edit === null) {
      return;
    }
    const active = document.activeElement as HTMLElement | null;
    write(field, edit);
    active?.focus({ preventScroll: true });
  }

  function closePresets() {
    presetsOpen = false;
    void tick().then(() =>
      document
        .querySelector<HTMLElement>(".gacha-form [data-presets]")
        ?.focus(),
    );
  }

  // the size the chosen model recommends, once it is chosen
  $effect(() => {
    const model = models.list.find((one) => one.id === models.chosen);
    if (model !== undefined) {
      untrack(() => form.fit(model));
    }
  });

  /** The size the model chosen recommends: the shapes are taken at about its pixels. */
  const base = $derived(
    models.list.find((one) => one.id === models.chosen)?.recommended ?? null,
  );
  /** The shape the size filled in is of, if it is one of them. */
  const shape = $derived(
    base === null ? null : shapeOf(form.draft.width, form.draft.height, base),
  );

  /** A refusal of the desk for a LoRA the prompt names: told by the prompt. */
  const loraRefusal = $derived(
    form.refused?.startsWith("LoRA") === true
      ? `回せませんでした: ${form.refused}`
      : undefined,
  );

  // what is filled in is kept for the next visit
  $effect(() => {
    JSON.stringify(form.draft);
    untrack(() => form.keep());
  });

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    void form.submit(models.chosen);
  }
</script>

{#snippet browse(id: FieldId)}
  <PromptTools
    {id}
    onpresets={id === "positive" ? () => (presetsOpen = true) : undefined}
    onloras={id === "positive" && supportsLora
      ? () => (lorasOpen = true)
      : undefined}
    {loraCount}
  />
{/snippet}

<form class="desk-form gacha-form" novalidate aria-label="ガチャ" {onsubmit}>
  <!-- what is filled in: in a wide window it ends above what sends it, and scrolls within -->
  <div class="fill" data-fill use:scrollCues>
    <div class="cue top" aria-hidden="true"></div>
    <section class="card">
      <ModelPicker />
      {#if form.errors.model !== undefined}
        <p class="error">{form.errors.model}</p>
      {/if}
    </section>
    <section class="card">
      <PromptField
        id="positive"
        label="プロンプト"
        rows={4}
        bind:value={form.draft.positive}
        bind:element={form.prompt}
        error={form.errors.positive ?? loraRefusal}
        note={converting.failure ?? undefined}
        aside={browse}
        model={models.chosen}
      />
      <LoraChips
        prompt={form.draft.positive}
        {family}
        onstrength={applyLoraStrength}
        ontriggers={applyLoraTriggers}
        onremove={(name, words) => applyLoraRemove(name, words, false)}
        onemptyfocus={() =>
          fields.element("positive")?.focus({ preventScroll: true })}
      />
      {#if family === "sdxl" && linkedPose !== null && linkedPose.tags.trim() !== ""}
        <div class="pose-tags-bar" data-pose-tags>
          <span class="pose-tags-text">
            ポーズ補助タグ付与中: <code>{linkedPose.tags}</code>
          </span>
          <label class="pose-tags-toggle">
            <input
              type="checkbox"
              checked={!form.draft.apply_pose_tags}
              onchange={(e) => {
                form.draft.apply_pose_tags = !(
                  e.currentTarget as HTMLInputElement
                ).checked;
              }}
            />
            一時解除
          </label>
          <button
            type="button"
            class="btn compact"
            onclick={() => form.clearPose()}
          >
            紐付け解除
          </button>
        </div>
      {/if}
      <details class="fold" data-fold="negative">
        <summary
          >ネガティブ{#if form.draft.negative.trim() !== ""}<span class="filled"
              >入力あり</span
            >{/if}</summary
        >
        <PromptField
          id="negative"
          label="ネガティブ"
          quiet
          rows={2}
          bind:value={form.draft.negative}
          aside={browse}
        />
      </details>
      <SentPreview
        model={models.chosen}
        positive={form.draft.positive}
        negative={form.draft.negative}
        poseId={family === "sdxl" ? form.draft.pose_id : null}
        applyPoseTags={form.draft.apply_pose_tags}
      />
    </section>
    {#if family === "sdxl"}
      <section class="card">
        <ControlNetPanel
          bind:slots={form.draft.controlnets}
          prefix="gacha-cn"
          targetWidth={form.draft.width}
          targetHeight={form.draft.height}
          onpickpose={() => void openPosePicker()}
        />
        {#if form.errors.controlnets !== undefined}
          <p class="error" role="alert">{form.errors.controlnets}</p>
        {/if}
      </section>
    {/if}
    <section class="card" aria-labelledby="output-title">
      <h2 id="output-title">出力条件</h2>
      <div class="shapes" role="group" aria-label="縦横比">
        {#each SHAPES as one (one.id)}
          <button
            type="button"
            data-shape={one.id}
            aria-pressed={shape === one.id}
            disabled={base === null}
            onclick={() => base !== null && form.shape(one.ratio, base)}
            >{one.label}</button
          >
        {/each}
      </div>
      <div class="size">
        <div class="field">
          <label class="label" for="width">幅</label>
          <input
            id="width"
            type="number"
            inputmode="numeric"
            min="256"
            max="2048"
            step="16"
            bind:value={form.draft.width}
            aria-invalid={form.errors.width === undefined ? undefined : "true"}
            aria-describedby={form.errors.width === undefined
              ? undefined
              : "width-error"}
          />
        </div>
        <button
          class="icon-btn swap"
          type="button"
          aria-label="縦横を入れ替える"
          title="縦横を入れ替える"
          onclick={() => form.swap()}
        >
          <Icon name="arrow-left-right" />
        </button>
        <div class="field">
          <label class="label" for="height">高さ</label>
          <input
            id="height"
            type="number"
            inputmode="numeric"
            min="256"
            max="2048"
            step="16"
            bind:value={form.draft.height}
            aria-invalid={form.errors.height === undefined ? undefined : "true"}
            aria-describedby={form.errors.height === undefined
              ? undefined
              : "height-error"}
          />
        </div>
      </div>
      {#if form.errors.width !== undefined}
        <p class="error" id="width-error">{form.errors.width}</p>
      {/if}
      {#if form.errors.height !== undefined}
        <p class="error" id="height-error">{form.errors.height}</p>
      {/if}
      <div class="more">
        <div class="field">
          <label class="label" for="count">枚数</label>
          <input
            id="count"
            type="number"
            inputmode="numeric"
            min="1"
            max="100"
            step="1"
            bind:value={form.draft.count}
            aria-invalid={form.errors.count === undefined ? undefined : "true"}
            aria-describedby={form.errors.count === undefined
              ? undefined
              : "count-error"}
          />
        </div>
        <div class="field">
          <label class="label" for="seed">seed</label>
          <input
            id="seed"
            type="number"
            inputmode="numeric"
            min="0"
            step="1"
            placeholder="自動"
            bind:value={form.draft.seed}
            aria-invalid={form.errors.seed === undefined ? undefined : "true"}
            aria-describedby={form.errors.seed === undefined
              ? undefined
              : "seed-error"}
          />
        </div>
      </div>
      {#if form.errors.count !== undefined}
        <p class="error" id="count-error">{form.errors.count}</p>
      {/if}
      {#if form.errors.seed !== undefined}
        <p class="error" id="seed-error">{form.errors.seed}</p>
      {/if}
      <details class="fold" data-fold="sampling" bind:open={samplingOpen}>
        <summary
          >詳細条件（ステップ数・CFG）{#if form.draft.steps !== null || form.draft.cfg !== null}<span
              class="filled">指定あり</span
            >{/if}</summary
        >
        <div class="more">
          <div class="field">
            <label class="label" for="gacha-steps">ステップ数</label>
            <input
              id="gacha-steps"
              type="number"
              inputmode="numeric"
              min="1"
              max="150"
              step="1"
              placeholder={base !== null ? `${base.steps}（推奨）` : "推奨値"}
              bind:value={form.draft.steps}
              aria-invalid={form.errors.steps === undefined
                ? undefined
                : "true"}
              aria-describedby={form.errors.steps === undefined
                ? undefined
                : "steps-error"}
            />
          </div>
          <div class="field">
            <label class="label" for="gacha-cfg">CFG</label>
            <input
              id="gacha-cfg"
              type="number"
              inputmode="decimal"
              min="1"
              max="30"
              step="0.5"
              placeholder={base !== null ? `${base.cfg}（推奨）` : "推奨値"}
              bind:value={form.draft.cfg}
              aria-invalid={form.errors.cfg === undefined ? undefined : "true"}
              aria-describedby={form.errors.cfg === undefined
                ? undefined
                : "cfg-error"}
            />
          </div>
        </div>
        {#if form.errors.steps !== undefined}
          <p class="error" id="steps-error">{form.errors.steps}</p>
        {/if}
        {#if form.errors.cfg !== undefined}
          <p class="error" id="cfg-error">{form.errors.cfg}</p>
        {/if}
      </details>
    </section>
    <div class="cue bottom" aria-hidden="true"></div>
  </div>

  <!-- what sends it, below what is filled in and never over it -->
  <div class="send">
    <button class="btn primary" type="submit" aria-busy={form.sending}>
      {#if form.sending}<span class="spinner" aria-hidden="true"
        ></span>{/if}ガチャを回す
    </button>
    {#if form.refused !== null && loraRefusal === undefined}
      <p class="error" role="alert">投入できませんでした: {form.refused}</p>
    {/if}
  </div>
</form>

{#if presetsOpen}
  <PresetPicker
    prompt={form.draft.positive}
    {family}
    mode="gacha"
    onapply={applyPreset}
    onclose={closePresets}
  />
{/if}

{#if lorasOpen}
  <LoraPicker
    prompt={form.draft.positive}
    {family}
    onadd={applyLoraAdd}
    onremove={(lora) => applyLoraRemove(lora.name, loraTriggers(lora))}
    onclose={closeLoras}
  />
{/if}

{#if posesOpen}
  <Modal title="保存済みポーズから選ぶ" onclose={() => (posesOpen = false)}>
    {#if savedPoses.length === 0}
      <p class="pose-empty">保存済みポーズはありません。</p>
    {:else}
      <ul class="pose-pick-list">
        {#each savedPoses as pose (pose.id)}
          <li>
            <button
              type="button"
              class="btn pose-pick-btn"
              onclick={() => pickSavedPose(pose)}
            >
              <span class="pose-pick-name">{pose.name}</span>
              {#if pose.tags.trim() !== ""}
                <span class="pose-pick-tags">{pose.tags}</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </Modal>
{/if}

<style lang="sass">
  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    min-width: 0

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  input
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:focus-visible
      border-color: var(--c-accent)

    &[aria-invalid="true"]
      border-color: var(--c-danger)

  // what is written in a field that is folded away is told beside its name
  .filled
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    font-size: var(--fs-xs)
    font-weight: 400

  // the shapes a size is taken in, side by side; the one the size is of is pressed
  .shapes
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

    button
      flex: 1 1 auto
      min-height: 32px
      padding: 0 var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)
      background: transparent
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-xs)
      white-space: nowrap
      cursor: pointer

      &:hover:not(:disabled)
        background: var(--c-hover-1)

      &:disabled
        opacity: 0.5
        cursor: default

      &[aria-pressed="true"]
        border-color: var(--c-accent)
        background: var(--c-accent-subtle)
        color: var(--c-accent-text)
        font-weight: 600

  .size
    display: grid
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr)
    align-items: end
    gap: var(--sp-2)

  .swap
    margin-bottom: 4px

  .more
    display: grid
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr)
    gap: var(--sp-2)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .pose-tags-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-2)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    background: var(--c-accent-subtle)
    font-size: var(--fs-xs)

  .pose-tags-text
    flex: 1 1 180px
    color: var(--c-on-surface)
    overflow-wrap: anywhere

  .pose-tags-toggle
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    color: var(--c-on-surface)

  .pose-empty
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .pose-pick-list
    list-style: none
    margin: 0
    padding: 0
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .pose-pick-btn
    width: 100%
    display: flex
    flex-direction: column
    align-items: flex-start
    gap: 2px
    text-align: left

  .pose-pick-name
    font-weight: 600

  .pose-pick-tags
    color: var(--c-muted)
    font-size: var(--fs-xs)
</style>
