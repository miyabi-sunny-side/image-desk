<script lang="ts">
  // A flow kept or changed: its name and reading, and the templates it takes in their order,
  // each step editing what the step before made. A name another flow has is refused, and told.
  import { tick, untrack } from "svelte";

  import {
    Refused,
    changeFlow,
    createFlow,
    type Flow,
    type Template,
  } from "./api";
  import { moved, taken } from "./edits";
  import Icon from "./Icon.svelte";
  import { arranging } from "./keys";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import { whatItDoes } from "./templating";

  let {
    flow = null,
    templates,
    onclose,
  }: {
    /** The flow changed, null for a new one. */
    flow?: Flow | null;
    /** The templates a step can take. */
    templates: Template[];
    onclose: (saved: Flow | null) => void;
  } = $props();

  /** How many steps a flow takes at most. */
  const MOST = 10;
  const begun = untrack(() => flow);
  let name = $state(begun?.name ?? "");
  let reading = $state(begun?.reading ?? "");
  let steps = $state<number[]>(begun?.steps.map((step) => step.template) ?? []);
  let adding = $state(untrack(() => String(templates[0]?.id ?? "")));
  let errors = $state<{ name?: string; steps?: string }>({});
  let failed = $state<string | null>(null);
  let saving = $state(false);
  let list = $state<HTMLElement | undefined>();

  $effect(() => {
    void tick().then(() => document.getElementById("flow-name")?.focus());
  });

  function templateOf(id: number): Template | undefined {
    return templates.find((one) => one.id === id);
  }

  function told(id: number): string {
    const template = templateOf(id);
    if (template === undefined) {
      return "";
    }
    const model =
      models.list.find((one) => one.id === template.model)?.name ??
      template.model ??
      "";
    return whatItDoes(template, model);
  }

  async function focusStep(index: number) {
    await tick();
    const all = list?.querySelectorAll<HTMLElement>("[data-step]") ?? [];
    (
      all[Math.max(0, Math.min(index, all.length - 1))] ??
      document.getElementById("flow-add")
    )?.focus();
  }

  function move(index: number, step: -1 | 1) {
    steps = moved(steps, index, step);
    void focusStep(Math.max(0, Math.min(index + step, steps.length - 1)));
  }

  function remove(index: number) {
    steps = taken(steps, index);
    void focusStep(index);
  }

  /** The keys of the step they are on, one stop for each: Shift and an arrow move it, Delete
   * takes it off. */
  function onstepkey(event: KeyboardEvent, index: number) {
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

  function add() {
    const id = Number(adding);
    if (Number.isInteger(id) && id > 0 && steps.length < MOST) {
      steps = [...steps, id];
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
    } else if (steps.length === 0) {
      errors = { steps: "段を1つ以上足してください" };
    }
    if (Object.keys(errors).length > 0) {
      return;
    }
    const given = {
      name: name.trim(),
      steps: [...steps],
      ...(reading.trim() === "" ? {} : { reading: reading.trim() }),
    };
    saving = true;
    try {
      onclose(
        begun === null
          ? await createFlow(given)
          : await changeFlow(begun.id, given),
      );
    } catch (error) {
      if (
        error instanceof Refused &&
        error.status === 409 &&
        error.message.startsWith("name")
      ) {
        errors = { name: "同じ名前の流れがあります。別の名前にしてください" };
        document.getElementById("flow-name")?.focus();
      } else {
        failed = error instanceof Error ? error.message : String(error);
      }
    } finally {
      saving = false;
    }
  }
</script>

<Modal
  title={begun === null ? "新しい流れ" : "流れを変える"}
  size="wide"
  onclose={() => onclose(null)}
>
  <form class="flow-editor" {onsubmit} novalidate>
    <div class="names">
      <div class="field">
        <label class="label" for="flow-name">名前</label>
        <input
          id="flow-name"
          type="text"
          autocomplete="off"
          maxlength="100"
          bind:value={name}
          aria-invalid={errors.name === undefined ? undefined : "true"}
          aria-describedby={errors.name === undefined
            ? undefined
            : "flow-name-error"}
        />
        {#if errors.name !== undefined}
          <p class="error" id="flow-name-error">{errors.name}</p>
        {/if}
      </div>
      <div class="field">
        <label class="label" for="flow-reading">読み（かな・任意）</label>
        <input
          id="flow-reading"
          type="text"
          autocomplete="off"
          bind:value={reading}
        />
      </div>
    </div>

    <fieldset class="steps">
      <legend class="label">
        段<span class="count">{steps.length}/{MOST}</span>
      </legend>
      <p class="muted">
        上から順に、前の段の絵を次の段の1枚目にして描きます。段ごとに1枚です
      </p>
      {#if steps.length > 0}
        <ol class="rows" bind:this={list}>
          {#each steps as id, index (`${index}-${id}`)}
            <li>
              <!-- one stop for each step: its keys move it and take it off -->
              <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
              <span
                class="step"
                tabindex="0"
                role="group"
                aria-label="{index + 1}段目: {templateOf(id)?.name ??
                  `型 ${id}`}"
                data-step
                aria-keyshortcuts="Shift+ArrowUp Shift+ArrowDown Delete"
                onkeydown={(event) => onstepkey(event, index)}
              >
                <span class="number">{index + 1}</span>
                <span class="text">
                  <span class="name">{templateOf(id)?.name ?? `型 ${id}`}</span>
                  <span class="tell">{told(id)}</span>
                </span>
              </span>
              <span class="actions">
                <button
                  class="icon-btn"
                  type="button"
                  tabindex="-1"
                  aria-label="{index + 1}段目を前へ"
                  title="前へ"
                  disabled={index === 0}
                  onclick={() => move(index, -1)}
                >
                  <Icon name="chevron-up" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  tabindex="-1"
                  aria-label="{index + 1}段目を後へ"
                  title="後へ"
                  disabled={index === steps.length - 1}
                  onclick={() => move(index, 1)}
                >
                  <Icon name="chevron-down" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  tabindex="-1"
                  aria-label="{index + 1}段目を外す"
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
      {#if errors.steps !== undefined}
        <p class="error">{errors.steps}</p>
      {/if}
      {#if templates.length === 0}
        <p class="muted">型がまだありません。先に型を作ってください</p>
      {:else}
        <div class="add">
          <label class="hidden" for="flow-add">足す型</label>
          <select id="flow-add" bind:value={adding}>
            {#each templates as template (template.id)}
              <option value={String(template.id)}>{template.name}</option>
            {/each}
          </select>
          <button
            class="btn"
            type="button"
            disabled={steps.length >= MOST}
            onclick={add}>段を足す</button
          >
        </div>
      {/if}
    </fieldset>
    {#if failed !== null}
      <p class="error" role="alert">保存できませんでした: {failed}</p>
    {/if}
    <div class="buttons">
      <button class="btn" type="button" onclick={() => onclose(null)}>
        キャンセル
      </button>
      <button class="btn" type="submit" aria-busy={saving}>
        {#if saving}<span class="spinner" aria-hidden="true"></span>{/if}保存
      </button>
    </div>
  </form>
</Modal>

<style lang="sass">
  .flow-editor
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

  input, select
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  .steps
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0
    margin: 0
    padding: 0
    border: none

    legend
      padding: 0

  .count
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

  .rows
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

    li
      display: flex
      align-items: center
      gap: var(--sp-2)
      padding: var(--sp-1) 0
      border-bottom: 1px solid var(--c-border)

  .step
    display: flex
    flex: 1
    align-items: center
    gap: var(--sp-2)
    min-width: 0
    min-height: 44px
    padding: 0 var(--sp-1)
    border-radius: var(--radius-sm)

  .number
    flex-shrink: 0
    min-width: 20px
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums
    text-align: right

  .text
    display: flex
    flex-direction: column
    min-width: 0

  .name
    font-weight: 600
    overflow-wrap: anywhere

  .tell
    overflow: hidden
    color: var(--c-muted)
    font-size: var(--fs-sm)
    text-overflow: ellipsis
    white-space: nowrap

  .actions
    display: flex
    flex-shrink: 0

    .icon-btn:disabled
      opacity: 0.4
      cursor: default

  .add
    display: flex
    gap: var(--sp-2)

    select
      flex: 1
      min-width: 0

  .hidden
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap

  .muted
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  // what keeps it or calls it off stays at the foot of the dialog while it scrolls, so that
  // it is seen in a low window as well
  .buttons
    position: sticky
    bottom: calc(var(--sp-4) * -1)
    z-index: 1
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
    margin-bottom: calc(var(--sp-4) * -1)
    padding: var(--sp-2) 0 var(--sp-4)
    border-top: 1px solid var(--c-border)
    background: var(--c-surface-raised)
</style>
