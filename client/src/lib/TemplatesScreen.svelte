<script lang="ts">
  // The templates of edits and the flows of them, each kept, changed and let go of; and the runs
  // of the flows, each step with where it stands and the picture it made, stopped on asking.
  import { tick } from "svelte";

  import {
    Refused,
    cancelRun,
    deleteFlow,
    deleteTemplate,
    fetchFlows,
    fetchRuns,
    fetchTemplates,
    finalSmall,
    type Flow,
    type Run,
    type Template,
  } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import { feed } from "./feed.svelte";
  import FlowEditor from "./FlowEditor.svelte";
  import Icon from "./Icon.svelte";
  import { loadModels, models } from "./models.svelte";
  import TemplateEditor from "./TemplateEditor.svelte";
  import { progress, stepName, taking, whatItDoes } from "./templating";

  let templates = $state<Template[]>([]);
  let flows = $state<Flow[]>([]);
  let runs = $state<Run[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  /** The template or flow being changed (null for a new one), or let go of. */
  let editingTemplate = $state<Template | null | undefined>(undefined);
  let editingFlow = $state<Flow | null | undefined>(undefined);
  let removing = $state<
    { kind: "template"; one: Template } | { kind: "flow"; one: Flow } | null
  >(null);
  let failed = $state<string | null>(null);

  async function load() {
    try {
      [templates, flows, runs] = await Promise.all([
        fetchTemplates(),
        fetchFlows(),
        fetchRuns(),
      ]);
      reading = "ready";
    } catch {
      reading = "error";
    }
  }

  $effect(() => {
    void loadModels();
    void load();
  });

  // the runs go on as the queue does: read again on each of its changes
  $effect(() => {
    if (feed.reads > 0) {
      void fetchRuns().then(
        (read) => (runs = read),
        () => {},
      );
    }
  });

  function modelName(template: Template): string {
    return (
      models.list.find((one) => one.id === template.model)?.name ??
      template.model ??
      ""
    );
  }

  async function focusOn(selector: string, fallback: string) {
    await tick();
    (
      document.querySelector<HTMLElement>(selector) ??
      document.querySelector<HTMLElement>(fallback)
    )?.focus();
  }

  async function templateClosed(saved: Template | null, was: Template | null) {
    editingTemplate = undefined;
    if (saved !== null) {
      await load();
    }
    const id = saved?.id ?? was?.id;
    await focusOn(`[data-template="${id}"] [data-edit]`, "[data-new-template]");
  }

  async function flowClosed(saved: Flow | null, was: Flow | null) {
    editingFlow = undefined;
    if (saved !== null) {
      await load();
    }
    const id = saved?.id ?? was?.id;
    await focusOn(`[data-flow="${id}"] [data-edit]`, "[data-new-flow]");
  }

  async function remove(what: NonNullable<typeof removing>) {
    removing = null;
    failed = null;
    try {
      if (what.kind === "template") {
        await deleteTemplate(what.one.id);
      } else {
        await deleteFlow(what.one.id);
      }
      await load();
      await focusOn(
        what.kind === "template" ? "[data-new-template]" : "[data-new-flow]",
        "h1",
      );
    } catch (error) {
      const names =
        what.kind === "template" &&
        error instanceof Refused &&
        error.status === 409
          ? taking(flows, what.one.id)
          : [];
      failed =
        names.length > 0
          ? `流れ${names.map((name) => `「${name}」`).join("")}が使っているので、型「${what.one.name}」は消せません。流れから外すと消せます`
          : `できませんでした: ${error instanceof Error ? error.message : String(error)}`;
      await focusOn(`[data-${what.kind}="${what.one.id}"] [data-remove]`, "h1");
    }
  }

  async function stop(run: Run) {
    failed = null;
    try {
      const stopped = await cancelRun(run.id);
      runs = runs.map((one) => (one.id === stopped.id ? stopped : one));
    } catch (error) {
      failed = `止められませんでした: ${error instanceof Error ? error.message : String(error)}`;
    }
  }

  const RUN_STATES: Record<Run["state"], string> = {
    running: "進行中",
    done: "完了",
    failed: "失敗",
    cancelled: "取り消し",
  };
</script>

<div class="templates" data-screen="templates">
  <h1 tabindex="-1">型と流れ</h1>
  {#if failed !== null}
    <p class="error" role="alert">{failed}</p>
  {/if}
  {#if reading === "loading"}
    <p class="state-line">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if reading === "error"}
    <p class="state-line">
      読み込めませんでした
      <button class="btn" type="button" onclick={() => void load()}
        >再試行</button
      >
    </p>
  {:else}
    <section aria-labelledby="templates-title">
      <div class="head">
        <h2 id="templates-title">型</h2>
        <button
          class="btn"
          type="button"
          data-new-template
          onclick={() => (editingTemplate = null)}
        >
          <Icon name="plus" />新しい型
        </button>
      </div>
      {#if templates.length === 0}
        <p class="state-line">
          型はまだありません。加工の画面の「型として保存」か、ここで作れます
        </p>
      {:else}
        <ul class="list">
          {#each templates as template (template.id)}
            <li data-template={template.id}>
              <div class="text">
                <p class="name">
                  {template.name}{#if template.reading !== null}<span
                      class="reading">{template.reading}</span
                    >{/if}
                </p>
                <p class="tell">{whatItDoes(template, modelName(template))}</p>
                {#if template.tool === null}
                  <p class="about">
                    <span>参照 {template.references.length}枚</span>
                    <span>{template.count}枚作る</span>
                  </p>
                {/if}
              </div>
              <button
                class="icon-btn"
                type="button"
                data-edit
                aria-label="型「{template.name}」を変える"
                title="変える"
                onclick={() => (editingTemplate = template)}
              >
                <Icon name="pencil" />
              </button>
              <button
                class="icon-btn"
                type="button"
                data-remove
                aria-label="型「{template.name}」を消す"
                title="消す"
                onclick={() => (removing = { kind: "template", one: template })}
              >
                <Icon name="trash" />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <section aria-labelledby="flows-title">
      <div class="head">
        <h2 id="flows-title">流れ</h2>
        <button
          class="btn"
          type="button"
          data-new-flow
          disabled={templates.length === 0}
          onclick={() => (editingFlow = null)}
        >
          <Icon name="plus" />新しい流れ
        </button>
      </div>
      {#if flows.length === 0}
        <p class="state-line">
          流れはまだありません。型を順に並べると、棚の絵に1回で通せます
        </p>
      {:else}
        <ul class="list">
          {#each flows as flow (flow.id)}
            <li data-flow={flow.id}>
              <div class="text">
                <p class="name">
                  {flow.name}{#if flow.reading !== null}<span class="reading"
                      >{flow.reading}</span
                    >{/if}
                </p>
                <p class="tell">
                  {flow.steps.map((step) => step.name).join(" → ")}
                </p>
              </div>
              <button
                class="icon-btn"
                type="button"
                data-edit
                aria-label="流れ「{flow.name}」を変える"
                title="変える"
                onclick={() => (editingFlow = flow)}
              >
                <Icon name="pencil" />
              </button>
              <button
                class="icon-btn"
                type="button"
                data-remove
                aria-label="流れ「{flow.name}」を消す"
                title="消す"
                onclick={() => (removing = { kind: "flow", one: flow })}
              >
                <Icon name="trash" />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <section aria-labelledby="runs-title">
      <div class="head">
        <h2 id="runs-title">通した流れ</h2>
      </div>
      {#if runs.length === 0}
        <p class="state-line">
          まだ通していません。棚の絵の「使う」から流れを当てられます
        </p>
      {:else}
        <ul class="list runs">
          {#each runs as run (run.id)}
            <li data-run={run.id} data-state={run.state}>
              <div class="text">
                <p class="name">
                  {run.name}
                  <span class="reading"
                    >{RUN_STATES[run.state]}・{progress(run)}</span
                  >
                </p>
                <!-- the picture it began from, then what each step made, in order -->
                <ol class="steps" aria-label="段">
                  <li>
                    <img
                      class="checker"
                      src={finalSmall(run.picture)}
                      alt="元の絵"
                      loading="lazy"
                    />
                    <span class="step-name">元の絵</span>
                  </li>
                  {#each run.steps as step, index (index)}
                    <li data-step-state={step.state}>
                      {#if step.picture !== null}
                        <img
                          class="checker"
                          src={finalSmall(step.picture)}
                          alt="{index + 1}段目の絵"
                          loading="lazy"
                        />
                      {:else}
                        <span class="none" aria-hidden="true">
                          {#if step.state === "running"}<span class="spinner"
                            ></span>{/if}
                        </span>
                      {/if}
                      <span class="step-name"
                        >{index + 1}. {step.name}・{stepName(step.state)}</span
                      >
                    </li>
                  {/each}
                </ol>
                {#if run.error !== null}
                  <p class="error">止まりました: {run.error}</p>
                {/if}
              </div>
              {#if run.state === "running"}
                <button
                  class="btn"
                  type="button"
                  data-stop
                  aria-label="流れ「{run.name}」を取り消す"
                  onclick={() => void stop(run)}>取り消す</button
                >
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>

{#if editingTemplate !== undefined}
  {@const was = editingTemplate}
  <TemplateEditor
    template={was}
    onclose={(saved) => void templateClosed(saved, was)}
  />
{/if}

{#if editingFlow !== undefined}
  {@const was = editingFlow}
  <FlowEditor
    flow={was}
    {templates}
    onclose={(saved) => void flowClosed(saved, was)}
  />
{/if}

{#if removing !== null}
  {@const what = removing}
  <ConfirmModal
    title={what.kind === "template" ? "型を消す" : "流れを消す"}
    message={what.kind === "template"
      ? `型「${what.one.name}」を消します。参照の絵は棚に残ります。`
      : `流れ「${what.one.name}」を消します。通した流れの記録と絵は残ります。`}
    action="消す"
    onconfirm={() => void remove(what)}
    onclose={() => {
      const selector = `[data-${what.kind}="${what.one.id}"] [data-remove]`;
      removing = null;
      void focusOn(selector, "h1");
    }}
  />
{/if}

<style lang="sass">
  .templates
    display: flex
    flex-direction: column
    gap: var(--sp-5)
    width: 100%
    max-width: 720px
    margin: 0 auto

  h1
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

    &:focus
      outline: none

  section
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)

    .btn
      display: inline-flex
      flex-shrink: 0
      align-items: center
      gap: var(--sp-1)

  h2
    margin: 0
    font-size: var(--fs-lg)
    font-weight: 600

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

    > li
      display: flex
      align-items: center
      gap: var(--sp-1)
      padding: var(--sp-3) 0
      border-bottom: 1px solid var(--c-border)

  .text
    flex: 1
    min-width: 0

  p
    margin: 0

  .name
    overflow-wrap: anywhere
    font-weight: 600

  .reading
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 400

  .tell
    display: -webkit-box
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .about
    display: flex
    gap: var(--sp-3)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  // the picture a run began from and what each step made, each 64px, its step told under it
  .steps
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin: var(--sp-2) 0 0
    padding: 0
    list-style: none

    li
      display: flex
      flex-direction: column
      gap: 2px
      width: 96px

    img, .none
      width: 64px
      height: 64px
      object-fit: cover
      border-radius: var(--radius-sm)

    .none
      display: flex
      align-items: center
      justify-content: center
      background: var(--c-wash-base)

    li[data-step-state="failed"] .step-name
      color: var(--c-danger)

  .step-name
    color: var(--c-muted)
    font-size: var(--fs-xs)
    overflow-wrap: anywhere

  .runs > li
    align-items: flex-start

  .btn:disabled
    opacity: 0.5
    cursor: default

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  .state-line
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
