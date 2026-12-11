<script lang="ts">
  // The unified 6-mode image processing workbench (`/edit`):
  // `instruction`, `cutout`, `upscale`, `turnaround`, `img2img`, and `inpaint`.
  import { tick, untrack } from "svelte";

  import { finalSmall } from "./api";
  import CharacterChooser from "./CharacterChooser.svelte";
  import { converting } from "./convert.svelte";
  import { scrollCues } from "./cues";
  import { edit, EDIT_MODES, EDIT_MOST, editLargestSide } from "./edit.svelte";
  import EditImg2ImgMode from "./EditImg2ImgMode.svelte";
  import EditToolModes from "./EditToolModes.svelte";
  import { write } from "./editing";
  import { bundled, fitting, isStructuredJson, pictureTag } from "./edits";
  import { fields, type FieldId } from "./fields.svelte";
  import { shapeOf, SHAPES, shaped } from "./form";
  import Icon from "./Icon.svelte";
  import { arranging } from "./keys";
  import {
    familyLabel,
    loadModels,
    models,
    modelUnavailableReasons,
    modelUnavailableTag,
  } from "./models.svelte";
  import PresetPicker from "./PresetPicker.svelte";
  import { togglePreset } from "./presets";
  import PromptField from "./PromptField.svelte";
  import PromptTools from "./PromptTools.svelte";
  import SentPreview from "./SentPreview.svelte";
  import ShelfPicker from "./ShelfPicker.svelte";
  import TemplateEditor from "./TemplateEditor.svelte";
  import { fromEdit } from "./templating";
  import { toolByKind, toolFor, unusable } from "./tools";
  import { working } from "./working.svelte";

  let { oninpaint }: { oninpaint?: (id: number) => void } = $props();

  let picking = $state(false);
  let choosing = $state(false);
  let presetsOpen = $state(false);
  /** Whether the edit is being kept as a template. */
  let keeping = $state(false);
  let sizeOpen = $state(
    (edit.draft.width ?? null) !== null || (edit.draft.height ?? null) !== null,
  );
  $effect(() => {
    if (edit.errors.size !== undefined) {
      sizeOpen = true;
    }
  });

  // the models are read when the page opens on the edits, as the gachas read them
  $effect(() => {
    void loadModels();
  });

  // what is filled in is kept for the next visit
  $effect(() => {
    JSON.stringify(edit.draft);
    untrack(() => edit.keep());
  });

  const model = $derived(edit.model);
  const usable = $derived(edit.models.filter((one) => one.available));
  const unavailable = $derived(edit.models.filter((one) => !one.available));
  const busy = $derived(edit.sending || working.sending);
  const jsonPrompt = $derived(isStructuredJson(edit.draft.prompt));
  const ideogramSummary = $derived.by((): string | null => {
    const off: string[] = [];
    if (edit.draft.magicPrompt === false) {
      off.push("Magic Prompt オフ");
    }
    if (edit.draft.snapback === false) {
      off.push("Snapback オフ");
    }
    return off.length > 0 ? off.join("・") : null;
  });

  const cutoutTool = $derived(
    (edit.cutout.tool !== null
      ? models.tools.find(
          (t) => t.id === edit.cutout.tool && t.does === "cutout",
        )
      : undefined) ?? toolFor(models.tools, "cutout"),
  );
  const upscaleTool = $derived(
    (edit.upscale.tool !== null
      ? models.tools.find(
          (t) => t.id === edit.upscale.tool && t.does === "upscale",
        )
      : undefined) ?? toolFor(models.tools, "upscale"),
  );
  const turnaroundTool = $derived(
    toolByKind(models.tools, "minimini-h3-turnaround"),
  );

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    void edit.submitActive(oninpaint);
  }

  /** Why the active mode cannot be submitted yet, told beside the submit button. */
  const why = $derived.by((): string | null => {
    switch (edit.mode) {
      case "instruction":
        return model === null
          ? null
          : edit.draft.prompt.trim() === ""
            ? "指示を書くと加工できます"
            : null;
      case "cutout": {
        const bad = unusable(cutoutTool);
        if (bad !== null) return null;
        return edit.draft.inputs.length === 0
          ? "切り抜く絵を棚から選んでください"
          : null;
      }
      case "upscale": {
        const bad = unusable(upscaleTool);
        if (bad !== null) return null;
        return edit.draft.inputs.length === 0
          ? "高解像度化する絵を棚から選んでください"
          : null;
      }
      case "turnaround": {
        const bad = unusable(turnaroundTool);
        if (bad !== null) return null;
        return edit.draft.inputs.length === 0
          ? "回転させる絵を棚から選んでください"
          : null;
      }
      case "img2img":
        if (edit.sdxlModel === null) return null;
        if (edit.draft.inputs.length === 0) {
          return "差分を作る元画像を棚から選んでください";
        }
        return edit.img2img.positive.trim() === ""
          ? "プロンプトを入力してください"
          : null;
      case "inpaint":
        if (!models.inpaint || edit.sdxlModel === null) return null;
        return edit.draft.inputs.length === 0
          ? "描き直す絵を棚から選んでください"
          : null;
    }
  });

  const submitDisabled = $derived.by((): boolean => {
    if (why !== null || busy) return true;
    switch (edit.mode) {
      case "instruction":
        return model === null;
      case "cutout":
        return unusable(cutoutTool) !== null || edit.draft.inputs.length === 0;
      case "upscale":
        return unusable(upscaleTool) !== null || edit.draft.inputs.length === 0;
      case "turnaround":
        return (
          unusable(turnaroundTool) !== null || edit.draft.inputs.length === 0
        );
      case "img2img":
        return edit.sdxlModel === null || edit.draft.inputs.length === 0;
      case "inpaint":
        return (
          !models.inpaint ||
          edit.sdxlModel === null ||
          edit.draft.inputs.length === 0
        );
    }
  });

  const submitLabel = $derived.by((): string => {
    const n = edit.draft.inputs.length;
    switch (edit.mode) {
      case "instruction":
        return `加工する${edit.others.length > 0 ? `（${edit.others.length + 1}モデル）` : ""}`;
      case "cutout":
        return `背景を切り抜く${n > 1 ? `（${n}枚）` : ""}`;
      case "upscale":
        return `高解像度化する${n > 1 ? `（${n}枚）` : ""}`;
      case "turnaround":
        return "360°回転を作成";
      case "img2img":
        return "差分を作る";
      case "inpaint":
        return "マスクを塗って描き直す";
    }
  });

  /** A dialog that `selector` opened closed: the keys go back to that button, else, it being
   * of no use now (the model takes no more), on to the instruction. */
  async function backTo(selector: string) {
    await tick();
    const opener = document.querySelector<HTMLButtonElement>(selector);
    if (opener !== null && !opener.disabled) {
      opener.focus();
    } else {
      fields.element("positive")?.focus();
    }
  }

  async function chosen() {
    choosing = false;
    await backTo("[data-from-character]");
  }

  /** Puts the keys on the picture at `index` of the pictures, else on the button that picks
   * pictures from the shelf. */
  async function focusInput(index: number) {
    await tick();
    const pictures = document.querySelectorAll<HTMLElement>(
      ".edit-form [data-input] [data-picture]",
    );
    (
      pictures[Math.min(index, pictures.length - 1)] ??
      document.querySelector<HTMLElement>("[data-pick]")
    )?.focus();
  }

  function move(index: number, step: -1 | 1) {
    edit.move(index, step);
    const to = index + step;
    void focusInput(to < 0 || to >= edit.draft.inputs.length ? index : to);
  }

  function remove(index: number) {
    edit.remove(index);
    void focusInput(index);
  }

  /** The keys of the picture they are on, one stop for each: Shift and an arrow move it,
   * Delete takes it off, Enter writes its name into the instruction. */
  function onpicturekey(event: KeyboardEvent, index: number) {
    if (event.key === "Enter" && !event.isComposing && !event.repeat) {
      event.preventDefault();
      name(index + 1);
      return;
    }
    const act = arranging(event);
    if (act === null) {
      return;
    }
    event.preventDefault();
    if (act === "remove") {
      remove(index);
    } else {
      move(index, act === "earlier" ? -1 : 1);
    }
  }

  /** Writes the name of picture `n` into the instruction at its caret. */
  function name(n: number) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    write(
      field,
      pictureTag(field.value, field.selectionStart, n, model?.family),
    );
  }

  function applyPreset(body: string) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    const change = togglePreset(field.value, body);
    if (change === null) {
      return;
    }
    const active = document.activeElement as HTMLElement | null;
    write(field, change);
    active?.focus({ preventScroll: true });
  }

  const editBase = $derived(
    model?.recommended ?? { width: 1024, height: 1024 },
  );
  const editMaxSide = $derived(editLargestSide(model?.family));
  const editShape = $derived(
    shapeOf(edit.draft.width ?? null, edit.draft.height ?? null, editBase),
  );
  const AREA_PRESETS = $derived(
    [
      { side: 1024, label: "標準 1MP" },
      { side: 1440, label: "高精細 2MP" },
      { side: 2048, label: "大判 4MP" },
    ].filter((one) => one.side <= editMaxSide),
  );

  function setEditShape(ratio: readonly [number, number] | null) {
    if (ratio === null) {
      edit.draft.width = null;
      edit.draft.height = null;
      return;
    }
    const next = shaped(ratio, editBase);
    edit.draft.width = next.width;
    edit.draft.height = next.height;
  }

  function setEditArea(side: number) {
    edit.draft.width = side;
    edit.draft.height = side;
  }
</script>

{#snippet tools(id: FieldId)}
  <PromptTools
    {id}
    onpresets={id === "positive" ? () => (presetsOpen = true) : undefined}
  />
{/snippet}

<form class="desk-form edit-form" {onsubmit} novalidate aria-label="加工">
  <div class="modes" role="group" aria-label="加工の種類" data-edit-modes>
    {#each EDIT_MODES as item (item.id)}
      <button
        type="button"
        class="mode-btn"
        data-edit-mode={item.id}
        aria-pressed={edit.mode === item.id}
        onclick={() => edit.setMode(item.id)}
      >
        {item.label}
      </button>
    {/each}
  </div>

  <!-- what is filled in: in a wide window it ends above what sends it, and scrolls within -->
  <div class="fill" data-fill use:scrollCues>
    <div class="cue top" aria-hidden="true"></div>

    {#if edit.mode === "instruction"}
      <section class="card field">
        <label class="label" for="edit-model">加工のモデル</label>
        <select
          id="edit-model"
          value={model?.id ?? ""}
          disabled={usable.length === 0}
          onchange={(event) => edit.choose(event.currentTarget.value)}
        >
          {#if model === null}
            <option value="" disabled>使えるモデルがありません</option>
          {/if}
          {#each edit.models as one (one.id)}
            <option value={one.id} disabled={!one.available}>
              {one.name}（{familyLabel(
                one.family,
              )}・{one.pictures}枚まで）{modelUnavailableTag(one)}
            </option>
          {/each}
        </select>
        {#if usable.length > 1}
          <details class="also" open={(edit.draft.also ?? []).length > 0}>
            <summary
              >ほかのモデルにも頼む{edit.others.length > 0
                ? `（${edit.others.length}）`
                : ""}</summary
            >
            <div class="also-list">
              {#each usable.filter((one) => one.id !== model?.id) as one (one.id)}
                <label
                  ><input
                    type="checkbox"
                    checked={(edit.draft.also ?? []).includes(one.id)}
                    onchange={() => edit.toggleAlso(one.id)}
                  />{one.name}（{one.pictures}枚まで）</label
                >
              {/each}
            </div>
          </details>
        {/if}
        {#if unavailable.length > 0 && models.comfyuiError === null}
          <details class="fold" data-fold="unavailable-edit-models">
            <summary>利用できないモデル {unavailable.length}</summary>
            <ul class="unavailable-list">
              {#each unavailable as one (one.id)}
                <li>
                  <span class="unavailable-name">{one.name}</span>
                  <ul>
                    {#each modelUnavailableReasons(one) as reason (reason)}
                      <li>{reason}</li>
                    {/each}
                  </ul>
                </li>
              {/each}
            </ul>
          </details>
        {/if}
        {#if usable.length === 0}
          <p class="muted" role="status">
            加工の系統のモデルがまだ使えません。Ideogram 4.6 や
            H3-Image、P-Image-OSS などの加工モデルと対応バージョンの ComfyUI
            を入れると、ここで絵を加工できます。
          </p>
        {/if}
      </section>

      <section class="card">
        <fieldset class="inputs" disabled={model === null}>
          <div class="head">
            <legend class="label">
              入力の絵<span class="count"
                >{edit.draft.inputs.length}/{edit.limit}</span
              >
            </legend>
            <span class="head-actions">
              {#if oninpaint !== undefined}
                <button
                  class="btn compact"
                  type="button"
                  data-inpaint-first
                  disabled={edit.draft.inputs.length === 0}
                  title="1枚目の絵の一部を描き直す"
                  onclick={() => oninpaint?.(edit.draft.inputs[0])}
                >
                  一部を描き直す
                </button>
              {/if}
              <button
                class="btn compact"
                type="button"
                data-pick
                disabled={edit.draft.inputs.length >= edit.limit}
                onclick={() => (picking = true)}
              >
                棚から選ぶ
              </button>
              <button
                class="btn compact"
                type="button"
                data-from-character
                disabled={edit.draft.inputs.length >= edit.limit}
                onclick={() => (choosing = true)}
              >
                キャラクターから入れる
              </button>
            </span>
          </div>
          {#if edit.draft.inputs.length === 0}
            <p class="muted">
              絵なしなら指示の文だけから描きます。棚の絵は、拡大表示の「加工へ渡す」か、升でaを押しても足せます。
            </p>
          {:else}
            <ol class="chips">
              {#each edit.draft.inputs as input, index (input)}
                {@const n = index + 1}
                <li data-input={input}>
                  <!-- one stop for each picture: its keys do what its buttons do -->
                  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
                  <span
                    class="picture"
                    tabindex="0"
                    role="img"
                    aria-label="{n}枚目の絵"
                    aria-keyshortcuts="Shift+ArrowLeft Shift+ArrowRight Delete Enter"
                    title="Shift+←→で並べ替え、Deleteで外す、Enterで指示に札を入れる"
                    data-picture
                    onkeydown={(event) => onpicturekey(event, index)}
                  >
                    <span class="number" aria-hidden="true">{n}</span>
                    <img
                      class="checker"
                      src={finalSmall(input)}
                      alt=""
                      loading="lazy"
                    />
                  </span>
                  <span class="actions">
                    <button
                      class="icon-btn"
                      type="button"
                      tabindex="-1"
                      aria-label="{n}枚目を前へ"
                      title="前へ"
                      disabled={index === 0}
                      onclick={() => move(index, -1)}
                    >
                      <Icon name="chevron-left" />
                    </button>
                    <button
                      class="icon-btn"
                      type="button"
                      tabindex="-1"
                      aria-label="{n}枚目を後へ"
                      title="後へ"
                      disabled={index === edit.draft.inputs.length - 1}
                      onclick={() => move(index, 1)}
                    >
                      <Icon name="chevron-right" />
                    </button>
                    <button
                      class="tag"
                      type="button"
                      tabindex="-1"
                      aria-label="指示に{n}枚目の札を入れる"
                      title="指示に札を入れる"
                      onclick={() => name(n)}>札</button
                    >
                    <button
                      class="icon-btn"
                      type="button"
                      tabindex="-1"
                      aria-label="{n}枚目を外す"
                      title="外す"
                      onclick={() => remove(index)}
                    >
                      <Icon name="x" />
                    </button>
                  </span>
                </li>
              {/each}
            </ol>
          {/if}
          {#if edit.note !== null}
            <p class="note" role="status">{edit.note}</p>
          {/if}
          {#if edit.errors.inputs !== undefined}
            <p class="error">{edit.errors.inputs}</p>
          {/if}
        </fieldset>
      </section>

      <section class="card">
        <PromptField
          id="positive"
          label="指示"
          rows={4}
          bind:value={edit.draft.prompt}
          error={edit.errors.prompt}
          note={converting.failure ?? undefined}
          aside={tools}
          model={model?.id ?? null}
        />
        <SentPreview
          model={model?.id ?? null}
          positive={edit.draft.prompt}
          negative=""
        />
      </section>

      <section class="card" aria-labelledby="edit-output-title">
        <h2 id="edit-output-title">出力条件</h2>
        <div class="more">
          <div class="field">
            <label class="label" for="edit-count">枚数</label>
            <input
              id="edit-count"
              type="number"
              inputmode="numeric"
              min="1"
              max={EDIT_MOST}
              bind:value={edit.draft.count}
              aria-invalid={edit.errors.count === undefined
                ? undefined
                : "true"}
            />
            {#if edit.errors.count !== undefined}
              <p class="error">{edit.errors.count}</p>
            {/if}
          </div>
          <div class="field">
            <label class="label" for="edit-seed">seed</label>
            <input
              id="edit-seed"
              type="number"
              inputmode="numeric"
              placeholder="自動"
              bind:value={edit.draft.seed}
            />
          </div>
          <!-- the edit as it is, kept under a name, to be applied to other pictures -->
          <button
            class="btn compact keep"
            type="button"
            data-keep-template
            disabled={model === null}
            onclick={() => (keeping = true)}>型として保存</button
          >
        </div>

        <details class="fold" data-fold="edit-size" bind:open={sizeOpen}>
          <summary>
            出力サイズ{#if (edit.draft.width ?? null) !== null && (edit.draft.height ?? null) !== null}<span
                class="filled">{edit.draft.width}×{edit.draft.height}</span
              >{/if}
          </summary>
          <div class="size-fold">
            <div class="pills" role="group" aria-label="出力サイズプリセット">
              <button
                type="button"
                class="pill"
                aria-pressed={(edit.draft.width ?? null) === null &&
                  (edit.draft.height ?? null) === null}
                onclick={() => setEditShape(null)}
              >
                {edit.draft.inputs.length > 0
                  ? "自動（元画像）"
                  : "自動（推奨）"}
              </button>
              {#if edit.draft.inputs.length === 0}
                {#each SHAPES as shape (shape.id)}
                  <button
                    type="button"
                    class="pill"
                    aria-pressed={editShape === shape.id}
                    onclick={() => setEditShape(shape.ratio)}
                  >
                    {shape.label}
                  </button>
                {/each}
              {:else}
                {#each AREA_PRESETS as area (area.side)}
                  <button
                    type="button"
                    class="pill"
                    aria-pressed={edit.draft.width === area.side &&
                      edit.draft.height === area.side}
                    onclick={() => setEditArea(area.side)}
                  >
                    {area.label}
                  </button>
                {/each}
              {/if}
            </div>
            {#if edit.draft.inputs.length > 0}
              <p class="muted">
                入力画像があるときは1枚目の縦横比を保ち、幅×高さの画素数に合わせます。
              </p>
            {/if}
            <div class="more">
              <div class="field">
                <label class="label" for="edit-width">幅</label>
                <input
                  id="edit-width"
                  type="number"
                  inputmode="numeric"
                  min="256"
                  max={editMaxSide}
                  step={model?.family === "ideogram-4.6" ? 32 : 16}
                  placeholder="自動"
                  bind:value={edit.draft.width}
                  aria-invalid={edit.errors.size === undefined
                    ? undefined
                    : "true"}
                  aria-describedby={edit.errors.size === undefined
                    ? undefined
                    : "edit-size-error"}
                />
              </div>
              <div class="field">
                <label class="label" for="edit-height">高さ</label>
                <input
                  id="edit-height"
                  type="number"
                  inputmode="numeric"
                  min="256"
                  max={editMaxSide}
                  step={model?.family === "ideogram-4.6" ? 32 : 16}
                  placeholder="自動"
                  bind:value={edit.draft.height}
                  aria-invalid={edit.errors.size === undefined
                    ? undefined
                    : "true"}
                  aria-describedby={edit.errors.size === undefined
                    ? undefined
                    : "edit-size-error"}
                />
              </div>
            </div>
            {#if edit.errors.size !== undefined}
              <p class="error" id="edit-size-error">{edit.errors.size}</p>
            {/if}
          </div>
        </details>

        {#if edit.usesIdeogram46}
          <details class="fold" data-fold="ideogram-options">
            <summary>
              Ideogram 4.6 詳細設定{#if ideogramSummary !== null}<span
                  class="filled">{ideogramSummary}</span
                >{/if}
            </summary>
            <div class="ideogram-options">
              <label class="toggle">
                <input
                  type="checkbox"
                  checked={edit.ideogram46SupportsMagicPrompt &&
                    edit.draft.magicPrompt !== false}
                  disabled={!edit.ideogram46SupportsMagicPrompt}
                  onchange={(event) => {
                    edit.draft.magicPrompt = event.currentTarget.checked;
                  }}
                />
                <span>Magic Prompt（指示を構造化 JSON へ変換）</span>
              </label>
              {#if !edit.ideogram46SupportsMagicPrompt}
                <p class="muted">
                  Magic Prompt LoRA が未導入のため、指示をそのまま送ります。
                </p>
              {:else if jsonPrompt}
                <p class="muted">
                  JSON 入力を検出したため、Magic Prompt を通さず直接送ります。
                </p>
              {/if}
              <label class="toggle">
                <input
                  type="checkbox"
                  checked={edit.draft.snapback !== false}
                  onchange={(event) => {
                    edit.draft.snapback = event.currentTarget.checked;
                  }}
                />
                <span>Snapback（非編集領域の劣化を防ぐ）</span>
              </label>
              <p class="muted">
                参照画像ありの編集で非変更部を保ちます。全体のリスタイル時はオフにします。
              </p>
            </div>
          </details>
        {/if}
      </section>
    {:else if edit.mode === "img2img"}
      <EditImg2ImgMode onpick={() => (picking = true)} />
    {:else}
      <EditToolModes onpick={() => (picking = true)} />
    {/if}

    <div class="cue bottom" aria-hidden="true"></div>
  </div>

  <!-- what sends it, below what is filled in and never over it -->
  <div class="send">
    <button
      class="btn primary"
      type="submit"
      disabled={submitDisabled}
      aria-busy={busy}
      aria-describedby={why === null ? undefined : "edit-why"}
    >
      {#if busy}<span class="spinner" aria-hidden="true"
        ></span>{/if}{submitLabel}
    </button>
    {#if why !== null}
      <p class="muted" id="edit-why" role="status">{why}</p>
    {/if}
    {#if edit.told !== null}
      <p class="told" role="status">{edit.told}</p>
    {/if}
    {#if edit.refused !== null}
      <p class="error" role="alert">頼めませんでした: {edit.refused}</p>
    {/if}
  </div>
</form>

{#if picking}
  <ShelfPicker
    lead={edit.activeLimit === 1
      ? "加工する絵を1枚選びます"
      : `選んだ順に入力の後ろへ足します（${edit.draft.inputs.length}/${edit.activeLimit}枚）`}
    chosen={edit.activeLimit === 1
      ? edit.draft.inputs.slice(0, 1)
      : edit.draft.inputs}
    note={edit.note}
    onpick={(id) => {
      const ok = edit.relay(id);
      if (ok && edit.activeLimit === 1) {
        picking = false;
        void backTo("[data-pick]");
      }
      return ok;
    }}
    onclose={() => {
      picking = false;
      void backTo("[data-pick]");
    }}
  />
{/if}

{#if keeping}
  <TemplateEditor
    start={fromEdit({ ...edit.draft, model: model?.id ?? null })}
    onclose={() => {
      keeping = false;
      void backTo("[data-keep-template]");
    }}
  />
{/if}

{#if choosing}
  <CharacterChooser
    title="キャラクターから入れる"
    lead="束の絵を先頭から入力の後ろへ入れます（{edit.draft.inputs
      .length}/{edit.limit}枚）"
    tell={(character) =>
      fitting(
        character.pictures.length,
        bundled(
          edit.draft.inputs,
          character.pictures.map((picture) => picture.id),
          edit.limit,
        ),
      )}
    onchoose={(character) => {
      edit.bring(
        character.name,
        character.pictures.map((picture) => picture.id),
      );
      void chosen();
    }}
    onclose={() => void chosen()}
  />
{/if}

{#if presetsOpen}
  <PresetPicker
    prompt={edit.draft.prompt}
    family={model?.family ?? null}
    mode="edit"
    inputs={edit.draft.inputs}
    note={edit.note}
    onapply={applyPreset}
    onbringCharacter={(character) =>
      edit.bring(
        character.name,
        character.pictures.map((picture) => picture.id),
      )}
    onclose={() => {
      presetsOpen = false;
      void backTo(".edit-form [data-presets]");
    }}
  />
{/if}

<style lang="sass">
  .modes
    display: grid
    grid-template-columns: repeat(3, minmax(0, 1fr))
    gap: var(--sp-1)
    flex: none

    @media (min-width: 1024px)
      padding: var(--sp-2) var(--sp-3)
      border-bottom: 1px solid var(--c-border)

  .mode-btn
    min-height: 32px
    padding: 0 var(--sp-1)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-muted)
    font: inherit
    font-size: var(--fs-sm)
    font-weight: 500
    white-space: nowrap
    overflow: hidden
    text-overflow: ellipsis
    cursor: pointer

    &:hover
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-text)
      font-weight: 600

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  select, input
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:disabled
      opacity: 0.5

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  .muted
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .told
    margin: 0
    color: var(--c-accent-text)
    font-size: var(--fs-sm)

  .inputs
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0
    margin: 0
    padding: 0
    border: none

  .head
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  legend
    float: left
    padding: 0

  .head-actions
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .count
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  // each picture with the number the instruction names it by, and what is done to it
  .chips
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

    li
      display: flex
      flex-direction: column
      gap: 2px
      padding: var(--sp-1)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)

  .picture
    position: relative
    border-radius: var(--radius-sm)

    img
      display: block
      width: 112px
      height: 72px
      object-fit: cover
      border-radius: var(--radius-sm)

  .number
    position: absolute
    top: 2px
    left: 2px
    min-width: 20px
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600
    text-align: center

  .actions
    display: flex
    justify-content: space-between

    .icon-btn
      width: 28px
      height: 28px

      :global(.icon)
        width: 16px
        height: 16px

  .tag
    min-width: 28px
    height: 28px
    padding: 0 var(--sp-1)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-xs)
    cursor: pointer

  .note
    margin: 0
    color: var(--c-on-surface)
    font-size: var(--fs-sm)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  // the other models the edit is asked of: folded, a line of the model's field
  .also
    font-size: var(--fs-sm)

    summary
      color: var(--c-muted)
      cursor: pointer

  .also-list
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    padding-top: var(--sp-1)

    label
      display: inline-flex
      align-items: center
      gap: var(--sp-1)
      min-height: 32px

    input
      min-height: 0
      padding: 0

  .keep
    flex-shrink: 0
    align-self: flex-end
    min-height: 44px

  .more
    display: flex
    gap: var(--sp-2)

    .field
      flex: 1
      min-width: 0

  .size-fold
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .pills
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .filled
    margin-left: auto
    color: var(--c-accent-text)
    font-size: var(--fs-xs)

  .unavailable-list
    list-style: none
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: var(--sp-1) 0 0
    padding-left: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)
    overflow-wrap: anywhere

    ul
      list-style: none
      margin: 2px 0 0
      padding-left: var(--sp-2)

  .unavailable-name
    color: var(--c-on-surface)
    font-weight: 500

  .ideogram-options
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding-top: var(--sp-1)

  .toggle
    display: inline-flex
    align-items: center
    gap: var(--sp-2)
    min-height: 36px
    font-size: var(--fs-sm)
    color: var(--c-on-surface)
    cursor: pointer

    input
      min-height: 0
      padding: 0
      flex-shrink: 0
</style>
