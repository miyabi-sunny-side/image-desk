<script lang="ts">
  // The templates of edits and the flows of them, each kept, changed and let go of; and the runs
  // of the flows, each step with where it stands and the picture it made, stopped on asking.
  import { tick } from "svelte";

  import {
    Refused,
    cancelRun,
    forgetRun,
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
  import HoldNotice from "./HoldNotice.svelte";
  import Icon from "./Icon.svelte";
  import { loadModels, models } from "./models.svelte";
  import Segments from "./Segments.svelte";
  import TemplateEditor from "./TemplateEditor.svelte";
  import {
    PART_STORAGE_KEY,
    partOf,
    progress,
    stepName,
    taking,
    whatItDoes,
    type Part,
  } from "./templating";

  let {
    onopen,
  }: {
    /** Opens a picture a run began from or made, in the viewer. */
    onopen?: (id: number) => void;
  } = $props();

  let title = $state<HTMLElement | undefined>();
  let templates = $state<Template[]>([]);
  let flows = $state<Flow[]>([]);
  let runs = $state<Run[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  /** The template or flow being changed (null for a new one), or let go of. */
  let editingTemplate = $state<Template | null | undefined>(undefined);
  let editingFlow = $state<Flow | null | undefined>(undefined);
  let removing = $state<
    | { kind: "template"; one: Template }
    | { kind: "flow"; one: Flow }
    | { kind: "run"; one: Run }
    | null
  >(null);
  let failed = $state<string | null>(null);

  const PARTS: { value: Part; label: string }[] = [
    { value: "templates", label: "型" },
    { value: "flows", label: "流れ" },
    { value: "runs", label: "実行履歴" },
  ];

  function keptPart(): Part {
    try {
      return partOf(window.localStorage.getItem(PART_STORAGE_KEY));
    } catch {
      // Storage can be unavailable (private mode).
      return partOf(null);
    }
  }

  /** The part shown: kept in the browser, for the next visit. */
  let part = $state<Part>(keptPart());

  function show(to: Part) {
    part = to;
    try {
      window.localStorage.setItem(PART_STORAGE_KEY, to);
    } catch {
      // Keeping it is best-effort.
    }
  }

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
    title?.focus({ preventScroll: true });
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
      } else if (what.kind === "flow") {
        await deleteFlow(what.one.id);
      } else {
        await forgetRun(what.one.id);
      }
      // the keys go on to the record after it (else the one before), when one is left
      const after = runs.findIndex((one) => one.id === what.one.id);
      await load();
      const next = runs[Math.min(after, runs.length - 1)];
      await focusOn(
        what.kind === "template"
          ? "[data-new-template]"
          : what.kind === "flow"
            ? "[data-new-flow]"
            : `[data-run="${next?.id}"] [data-forget]`,
        what.kind === "run" ? "#tab-runs" : "h1",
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
      await focusOn(
        `[data-${what.kind}="${what.one.id}"] ${what.kind === "run" ? "[data-forget]" : "[data-remove]"}`,
        "h1",
      );
    }
  }

  async function stop(run: Run) {
    failed = null;
    try {
      const stopped = await cancelRun(run.id);
      runs = runs.map((one) => (one.id === stopped.id ? stopped : one));
      // its button gone, the keys go on to the one in its place
      await focusOn(`[data-run="${run.id}"] [data-forget]`, "#tab-runs");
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

<!-- a picture of a run: opened when pressed, or told deleted from the shelf since -->
{#snippet picture(id: number, deleted: boolean, name: string)}
  {#if deleted}
    <span class="none gone" role="img" aria-label="{name}（消した絵）"
      >消した絵</span
    >
  {:else}
    <button
      class="picture"
      type="button"
      data-cell
      data-id={id}
      aria-label="{name}を開く"
      onclick={() => onopen?.(id)}
    >
      <img class="checker" src={finalSmall(id)} alt="" loading="lazy" />
    </button>
  {/if}
{/snippet}

<div class="screen templates" data-screen="templates">
  <!-- the templates, the flows of them and the flows run, one of the three at a time; what
       makes a new one of what is shown, at the end of the row -->
  <div class="screen-bar">
    <h1 tabindex="-1" bind:this={title}>型と流れ</h1>
    <Segments
      kind="tabs"
      label="型と流れの表示"
      options={PARTS}
      value={part}
      onchoose={show}
      controls="templates-part"
    />
    {#if reading === "ready" && part !== "runs"}
      <div class="end">
        {#if part === "templates"}
          <button
            class="btn primary compact"
            type="button"
            data-new-template
            onclick={() => (editingTemplate = null)}
          >
            <Icon name="plus" />新しい型
          </button>
        {:else}
          <button
            class="btn primary compact"
            type="button"
            data-new-flow
            disabled={templates.length === 0}
            onclick={() => (editingFlow = null)}
          >
            <Icon name="plus" />新しい流れ
          </button>
        {/if}
      </div>
    {/if}
  </div>
  <HoldNotice />
  {#if failed !== null}
    <p class="msg error" role="alert">{failed}</p>
  {/if}
  <div
    class="part"
    id="templates-part"
    role="tabpanel"
    aria-labelledby="tab-{part}"
  >
    {#if reading === "loading"}
      <p class="msg">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if reading === "error"}
      <p class="msg error" role="alert">
        読み込めませんでした
        <button class="btn compact" type="button" onclick={() => void load()}
          >再試行</button
        >
      </p>
    {:else if part === "templates"}
      {#if templates.length === 0}
        <p class="msg">
          型はまだありません。加工の画面の「型として保存」か、ここで作れます
        </p>
      {:else}
        <ul class="card lines">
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
                  <p class="meta">
                    <span>参照 {template.references.length}枚</span>
                    <span>{template.count}枚作る</span>
                  </p>
                {/if}
              </div>
              <div class="actions">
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
                  class="icon-btn danger"
                  type="button"
                  data-remove
                  aria-label="型「{template.name}」を消す"
                  title="消す"
                  onclick={() =>
                    (removing = { kind: "template", one: template })}
                >
                  <Icon name="trash" />
                </button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    {:else if part === "flows"}
      {#if flows.length === 0}
        <p class="msg">
          {templates.length === 0
            ? "流れはまだありません。型を作ると、順に並べて流れにできます"
            : "流れはまだありません。型を順に並べると、棚の絵に1回で通せます"}
        </p>
      {:else}
        <ul class="card lines">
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
              <div class="actions">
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
                  class="icon-btn danger"
                  type="button"
                  data-remove
                  aria-label="流れ「{flow.name}」を消す"
                  title="消す"
                  onclick={() => (removing = { kind: "flow", one: flow })}
                >
                  <Icon name="trash" />
                </button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    {:else if runs.length === 0}
      <p class="msg">
        まだ通していません。棚の絵の「使う」から流れを当てられます
      </p>
    {:else}
      <ul class="card lines runs" data-region="runs">
        {#each runs as run (run.id)}
          <li data-run={run.id} data-state={run.state}>
            <div class="text">
              <p class="name">
                {run.name}<span class="reading"
                  >{RUN_STATES[run.state]}・{progress(run)}</span
                >
              </p>
              <!-- the picture it began from, then what each step made, in order -->
              <ol class="steps" aria-label="段">
                <li>
                  {@render picture(run.picture, run.picture_deleted, "元の絵")}
                  <span class="step-name">元の絵</span>
                </li>
                {#each run.steps as step, index (index)}
                  <li data-step-state={step.state}>
                    {#if step.picture !== null}
                      {@render picture(
                        step.picture,
                        step.picture_deleted,
                        `${index + 1}段目の絵`,
                      )}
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
                <p class="msg error">止まりました: {run.error}</p>
              {/if}
            </div>
            <!-- one place: stopped while it runs, its record let go of once it ended -->
            <div class="actions">
              {#if run.state === "running"}
                <button
                  class="btn danger compact"
                  type="button"
                  data-stop
                  aria-label="流れ「{run.name}」を取り消す"
                  onclick={() => void stop(run)}>取り消す</button
                >
              {:else}
                <button
                  class="icon-btn danger"
                  type="button"
                  data-forget
                  aria-label="流れ「{run.name}」の記録を消す"
                  title="記録を消す"
                  onclick={() => (removing = { kind: "run", one: run })}
                >
                  <Icon name="trash" />
                </button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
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
    title={what.kind === "template"
      ? "型を消す"
      : what.kind === "flow"
        ? "流れを消す"
        : "記録を消す"}
    message={what.kind === "template"
      ? `型「${what.one.name}」を消します。参照の絵は棚に残ります。`
      : what.kind === "flow"
        ? `流れ「${what.one.name}」を消します。実行履歴と絵は残ります。`
        : `流れ「${what.one.name}」を通した記録を消します。消すのは記録だけで、できた絵は棚に残ります。`}
    action={what.kind === "run" ? "記録を消す" : "消す"}
    onconfirm={() => void remove(what)}
    onclose={() => {
      const selector = `[data-${what.kind}="${what.one.id}"] ${what.kind === "run" ? "[data-forget]" : "[data-remove]"}`;
      removing = null;
      void focusOn(selector, "h1");
    }}
  />
{/if}

<style lang="sass">
  .tell
    display: -webkit-box
    margin: 0
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2
    color: var(--c-muted)
    font-size: var(--fs-sm)

  // the picture a run began from and what each step made, each 64px with its step told beside
  // it: in columns of one width, as many as the row holds, one in a narrow window
  .steps
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr))
    gap: var(--sp-2) var(--sp-3)
    margin: var(--sp-1) 0 0
    padding: 0
    list-style: none

    li
      display: flex
      align-items: center
      gap: var(--sp-2)
      min-width: 0

    img, .none, .picture
      flex-shrink: 0
      width: 64px
      height: 64px
      object-fit: cover
      border-radius: var(--radius-sm)

    .picture
      display: block
      padding: 0
      border: none
      background: none
      cursor: pointer

    .none
      display: flex
      align-items: center
      justify-content: center
      background: var(--c-wash-base)

    // a picture deleted from the shelf since: told so, not opened
    .gone
      border: 1px dashed var(--c-border)
      color: var(--c-muted)
      font-size: var(--fs-xs)
      text-align: center

    li[data-step-state="failed"] .step-name
      color: var(--c-danger)

  .step-name
    flex: 1
    min-width: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  // what is done with a run at its top, beside its name
  .runs > li
    align-items: flex-start
</style>
