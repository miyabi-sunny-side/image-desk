<script lang="ts">
  // A template kept or changed: its name and reading, and what it does to the picture it is
  // applied to: a model that edits pictures with its instruction, the pictures it takes after
  // that one and how many it makes; or a tool. A name another template has is refused, and told.
  import { tick, untrack } from "svelte";

  import {
    Refused,
    changeTemplate,
    createTemplate,
    finalSmall,
    type Template,
    type TemplateGiven,
  } from "./api";
  import { editsPictures, models, modelUnavailableTag } from "./models.svelte";
  import Icon from "./Icon.svelte";
  import { arranging } from "./keys";
  import Modal from "./Modal.svelte";
  import { moved, taken } from "./edits";
  import PromptField from "./PromptField.svelte";
  import ShelfPicker from "./ShelfPicker.svelte";
  import { WORKS } from "./tools";

  let {
    template = null,
    start = null,
    onclose,
  }: {
    /** The template changed, null for a new one. */
    template?: Template | null;
    /** What a new one begins with: the edit it is made of. */
    start?: {
      model: string | null;
      prompt: string;
      references: number[];
      count: number;
      magicPrompt?: boolean;
      snapback?: boolean;
    } | null;
    onclose: (saved: Template | null) => void;
  } = $props();

  const begun = untrack(() => ({ template, start }));
  const editing = models.list.filter(editsPictures);
  let name = $state(begun.template?.name ?? "");
  let reading = $state(begun.template?.reading ?? "");
  let kind = $state<"model" | "tool">(
    begun.template?.tool !== null && begun.template?.tool !== undefined
      ? "tool"
      : "model",
  );
  let model = $state(
    begun.template?.model ??
      begun.start?.model ??
      editing.find((one) => one.available)?.id ??
      "",
  );
  let prompt = $state(begun.template?.prompt ?? begun.start?.prompt ?? "");
  let references = $state<number[]>(
    begun.template?.references ?? begun.start?.references ?? [],
  );
  let count = $state<number | null>(
    begun.template?.count ?? begun.start?.count ?? 1,
  );
  let magicPrompt = $state<boolean>(
    begun.template?.edit_options?.magic_prompt ??
      begun.start?.magicPrompt ??
      true,
  );
  let snapback = $state<boolean>(
    begun.template?.edit_options?.snapback ?? begun.start?.snapback ?? true,
  );
  let tool = $state(
    begun.template?.tool_id ??
      models.tools.find((one) => one.does === begun.template?.tool)?.id ??
      models.tools[0]?.id ??
      "",
  );
  let errors = $state<{ name?: string; prompt?: string; count?: string }>({});
  let failed = $state<string | null>(null);
  let saving = $state(false);
  let picking = $state(false);
  let list = $state<HTMLElement | undefined>();

  const chosenModel = $derived(editing.find((one) => one.id === model) ?? null);
  const isIdeogram46 = $derived(chosenModel?.family === "ideogram-4.6");
  const ideogramSummary = $derived.by((): string | null => {
    const off: string[] = [];
    if (!magicPrompt) off.push("Magic Prompt オフ");
    if (!snapback) off.push("Snapback オフ");
    return off.length > 0 ? off.join("・") : null;
  });

  /** The pictures the model takes: the one applied to first, then these. */
  const limit = $derived((chosenModel?.pictures ?? 1) - 1);

  $effect(() => {
    void tick().then(() => document.getElementById("template-name")?.focus());
  });

  async function focusReference(index: number) {
    await tick();
    const all = list?.querySelectorAll<HTMLElement>("[data-reference]") ?? [];
    (
      all[Math.min(index, all.length - 1)] ??
      document.querySelector<HTMLElement>("[data-pick-reference]")
    )?.focus();
  }

  function onreferencekey(event: KeyboardEvent, index: number) {
    const act = arranging(event);
    if (act === null) {
      return;
    }
    event.preventDefault();
    if (act === "remove") {
      references = taken(references, index);
      void focusReference(index);
    } else {
      const step = act === "earlier" ? -1 : 1;
      references = moved(references, index, step);
      void focusReference(
        Math.max(0, Math.min(index + step, references.length - 1)),
      );
    }
  }

  async function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) {
      return;
    }
    errors = {};
    failed = null;
    if (name.trim() === "") {
      errors = { name: "名前を書いてください" };
    } else if (kind === "model" && prompt.trim() === "") {
      errors = { prompt: "指示を書いてください" };
    } else if (
      kind === "model" &&
      (count === null || !Number.isInteger(count) || count < 1 || count > 16)
    ) {
      errors = { count: "枚数は1から16で入力してください" };
    }
    if (Object.keys(errors).length > 0) {
      return;
    }
    const imageTools = models.tools.filter(
      (one): one is typeof one & { does: "upscale" | "cutout" } =>
        one.does === "upscale" || one.does === "cutout",
    );
    const doing = imageTools.find((one) => one.id === tool);
    const given: TemplateGiven =
      kind === "model"
        ? {
            name: name.trim(),
            model,
            prompt,
            references: [...references],
            count: count as number,
            ...(isIdeogram46 && !magicPrompt ? { magic_prompt: false } : {}),
            ...(isIdeogram46 && !snapback ? { snapback: false } : {}),
          }
        : {
            name: name.trim(),
            tool: doing?.does ?? "upscale",
            ...(doing === undefined ? {} : { tool_id: doing.id }),
          };
    if (reading.trim() !== "") {
      given.reading = reading.trim();
    }
    saving = true;
    try {
      onclose(
        begun.template === null
          ? await createTemplate(given)
          : await changeTemplate(begun.template.id, given),
      );
    } catch (error) {
      if (
        error instanceof Refused &&
        error.status === 409 &&
        error.message.startsWith("name")
      ) {
        errors = { name: "同じ名前の型があります。別の名前にしてください" };
        document.getElementById("template-name")?.focus();
      } else {
        failed = error instanceof Error ? error.message : String(error);
      }
    } finally {
      saving = false;
    }
  }

  /** Ctrl+Enter keeps it from any field, and Enter from a line field; not while an IME
   * composes. */
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Enter") {
      return;
    }
    const line =
      event.target instanceof HTMLElement && event.target.tagName === "INPUT";
    if (event.isComposing || event.keyCode === 229) {
      if (line) {
        event.preventDefault();
      }
      return;
    }
    if (event.ctrlKey || event.metaKey || line) {
      event.preventDefault();
      (event.currentTarget as HTMLFormElement).requestSubmit();
    }
  }
</script>

<Modal
  title={begun.template === null ? "新しい型" : "型を変える"}
  size="wide"
  onclose={() => onclose(null)}
>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form
    class="template-editor"
    id="template-editor"
    {onsubmit}
    {onkeydown}
    novalidate
  >
    <div class="names">
      <div class="field">
        <label class="label" for="template-name">名前</label>
        <input
          id="template-name"
          type="text"
          autocomplete="off"
          maxlength="100"
          bind:value={name}
          aria-invalid={errors.name === undefined ? undefined : "true"}
          aria-describedby={errors.name === undefined
            ? undefined
            : "template-name-error"}
        />
        {#if errors.name !== undefined}
          <p class="error" id="template-name-error">{errors.name}</p>
        {/if}
      </div>
      <div class="field">
        <label class="label" for="template-reading">読み（かな・任意）</label>
        <input
          id="template-reading"
          type="text"
          autocomplete="off"
          bind:value={reading}
        />
      </div>
    </div>

    <fieldset class="kind">
      <legend class="label">すること</legend>
      <label
        ><input
          type="radio"
          value="model"
          bind:group={kind}
        />モデルで加工</label
      >
      <label
        ><input
          type="radio"
          value="tool"
          bind:group={kind}
          disabled={models.tools.length === 0}
        />道具</label
      >
    </fieldset>

    {#if kind === "model"}
      <div class="field">
        <label class="label" for="template-model">加工のモデル</label>
        <select id="template-model" bind:value={model}>
          {#each editing as one (one.id)}
            <option value={one.id} disabled={!one.available}
              >{one.name}（{one.pictures}枚まで）{modelUnavailableTag(
                one,
              )}</option
            >
          {/each}
        </select>
      </div>
      <PromptField
        id="template-prompt"
        label="指示"
        rows={3}
        bind:value={prompt}
        error={errors.prompt}
        model={model === "" ? null : model}
      />
      <fieldset class="references">
        <div class="head">
          <legend class="label">
            参照の絵<span class="count">{references.length}/{limit}</span>
          </legend>
          <button
            class="btn compact"
            type="button"
            data-pick-reference
            disabled={references.length >= limit}
            onclick={() => (picking = true)}>棚から選ぶ</button
          >
        </div>
        <p class="muted">
          当てた絵が1枚目になり、参照の絵は2枚目から順に入ります
        </p>
        {#if references.length > 0}
          <ol class="chips" bind:this={list}>
            {#each references as reference, index (reference)}
              <li>
                <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
                <img
                  class="checker"
                  src={finalSmall(reference)}
                  alt="{index + 2}枚目の絵"
                  tabindex="0"
                  data-reference
                  aria-keyshortcuts="Shift+ArrowLeft Shift+ArrowRight Delete"
                  onkeydown={(event) => onreferencekey(event, index)}
                />
                <span class="number" aria-hidden="true">{index + 2}</span>
                <button
                  class="icon-btn"
                  type="button"
                  tabindex="-1"
                  aria-label="{index + 2}枚目を外す"
                  title="外す"
                  onclick={() => {
                    references = taken(references, index);
                    void focusReference(index);
                  }}
                >
                  <Icon name="x" />
                </button>
              </li>
            {/each}
          </ol>
        {/if}
      </fieldset>
      <div class="field count-field">
        <label class="label" for="template-count">枚数</label>
        <input
          id="template-count"
          type="number"
          inputmode="numeric"
          min="1"
          max="16"
          bind:value={count}
          aria-invalid={errors.count === undefined ? undefined : "true"}
        />
        <p class="muted">流れの段では1枚</p>
        {#if errors.count !== undefined}
          <p class="error">{errors.count}</p>
        {/if}
      </div>
      {#if isIdeogram46}
        <details class="fold" data-fold="template-ideogram-options">
          <summary>
            Ideogram 4.6 詳細設定{#if ideogramSummary !== null}<span
                class="filled">{ideogramSummary}</span
              >{/if}
          </summary>
          <div class="ideogram-options">
            <label class="toggle">
              <input type="checkbox" bind:checked={magicPrompt} />
              <span>Magic Prompt（指示を構造化 JSON へ変換）</span>
            </label>
            <label class="toggle">
              <input type="checkbox" bind:checked={snapback} />
              <span>Snapback（非編集領域の劣化を防ぐ）</span>
            </label>
          </div>
        </details>
      {/if}
    {:else}
      <div class="field">
        <label class="label" for="template-tool">道具</label>
        <select id="template-tool" bind:value={tool}>
          {#each models.tools.filter((one): one is typeof one & { does: "upscale" | "cutout" } => one.does === "upscale" || one.does === "cutout") as one (one.id)}
            <option value={one.id}
              >{WORKS[one.does].made}（{one.name}）{one.available
                ? ""
                : "（未導入）"}</option
            >
          {/each}
        </select>
      </div>
    {/if}
  </form>

  <!-- what keeps it or calls it off: below what scrolls, seen in a low window as well -->
  {#snippet footer()}
    {#if failed !== null}
      <p class="error failed" role="alert">保存できませんでした: {failed}</p>
    {/if}
    <button class="btn" type="button" onclick={() => onclose(null)}>
      キャンセル
    </button>
    <button
      class="btn primary"
      type="submit"
      form="template-editor"
      aria-busy={saving}
    >
      {#if saving}<span class="spinner" aria-hidden="true"></span>{/if}保存
    </button>
  {/snippet}
</Modal>

{#if picking}
  <ShelfPicker
    lead="選んだ順に参照の後ろへ足します（{references.length}/{limit}枚）"
    chosen={references}
    onpick={(id) => {
      if (references.length < limit && !references.includes(id)) {
        references = [...references, id];
      }
    }}
    onclose={() => {
      picking = false;
      void tick().then(() =>
        document.querySelector<HTMLElement>("[data-pick-reference]")?.focus(),
      );
    }}
  />
{/if}

<style lang="sass">
  .template-editor
    display: flex
    flex-direction: column
    gap: var(--sp-4)

  .names
    display: grid
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr))
    gap: var(--sp-3)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  input:not([type="radio"]):not([type="checkbox"]), select
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  fieldset
    min-width: 0
    margin: 0
    padding: 0
    border: none

  .kind
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-4)

    legend
      float: left
      margin-right: var(--sp-2)
      padding: 0

    label
      display: inline-flex
      align-items: center
      gap: var(--sp-1)
      min-height: 32px

  .references
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

    legend
      float: left
      padding: 0

  .count
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .chips
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

    li
      position: relative

    img
      display: block
      width: 72px
      height: 72px
      object-fit: cover
      border-radius: var(--radius-sm)

    .icon-btn
      position: absolute
      top: 0
      right: 0
      width: 28px
      height: 28px
      background: var(--c-surface-raised)

  .number
    position: absolute
    top: 2px
    left: 2px
    min-width: 18px
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600
    text-align: center

  .count-field
    max-width: 200px

  .muted
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  // why it was not kept, over the whole of the foot of the dialog
  .failed
    flex-basis: 100%
    margin: 0

  .filled
    margin-left: auto
    color: var(--c-accent-text)
    font-size: var(--fs-xs)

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
</style>
