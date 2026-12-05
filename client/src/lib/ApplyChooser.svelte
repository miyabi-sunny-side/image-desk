<script lang="ts">
  // The templates and the flows to apply to pictures of the shelf: a template makes an edit of
  // each, a flow runs from each. Each tells what it does; a flow, its steps.
  import { tick } from "svelte";

  import { fetchFlows, fetchTemplates, type Flow, type Template } from "./api";
  import { applying } from "./applying.svelte";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import { whatItDoes } from "./templating";

  let { count, onclose }: { count: number; onclose: () => void } = $props();

  let templates = $state<Template[]>([]);
  let flows = $state<Flow[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  let busy = $state(false);
  let holder = $state<HTMLElement | undefined>();

  async function load() {
    reading = "loading";
    try {
      [templates, flows] = await Promise.all([fetchTemplates(), fetchFlows()]);
      reading = "ready";
    } catch {
      reading = "error";
    }
    // the keys, in the dialog before the lists came, go on to the first of them
    await tick();
    const dialog = holder?.closest<HTMLElement>("[role=dialog]");
    if (
      document.activeElement === document.body ||
      dialog?.contains(document.activeElement) === true
    ) {
      holder
        ?.querySelector<HTMLElement>("[data-template], [data-flow]")
        ?.focus();
    }
  }

  $effect(() => {
    void load();
  });

  function modelName(template: Template): string {
    return (
      models.list.find((one) => one.id === template.model)?.name ??
      template.model ??
      ""
    );
  }

  /** ↑ ↓ and j k go through the templates and the flows, as they are listed. */
  function onkeydown(event: KeyboardEvent) {
    const all = [
      ...(holder?.querySelectorAll<HTMLElement>(
        "[data-template], [data-flow]",
      ) ?? []),
    ];
    const at = all.indexOf(document.activeElement as HTMLElement);
    const step =
      event.key === "ArrowDown" || event.key === "j"
        ? 1
        : event.key === "ArrowUp" || event.key === "k"
          ? -1
          : 0;
    if (
      step === 0 ||
      at < 0 ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey
    ) {
      return;
    }
    event.preventDefault();
    all[Math.max(0, Math.min(at + step, all.length - 1))]?.focus();
  }

  async function choose(what: () => Promise<void>) {
    if (busy) {
      return;
    }
    busy = true;
    try {
      await what();
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="型・流れを当てる" {onclose}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="chooser" bind:this={holder} aria-busy={busy} {onkeydown}>
    <p class="muted">{count}枚に当てます。流れの段は1枚ずつ作ります</p>
    {#if reading === "loading"}
      <p class="muted" role="status">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if reading === "error"}
      <p class="msg error" role="alert">
        読み込めませんでした
        <button class="btn compact" type="button" onclick={() => void load()}
          >再試行</button
        >
      </p>
    {:else if templates.length === 0 && flows.length === 0}
      <p class="muted">
        型も流れもまだありません。加工の画面の「型として保存」か、「型と流れ」の画面で作れます
      </p>
    {:else}
      {#if templates.length > 0}
        <h3>型</h3>
        <ul class="list">
          {#each templates as template (template.id)}
            <li>
              <button
                type="button"
                data-template={template.id}
                disabled={busy}
                onclick={() => void choose(() => applying.template(template))}
              >
                <span class="name">{template.name}</span>
                <span class="tell"
                  >{whatItDoes(template, modelName(template))}{template.tool ===
                  null
                    ? `・${template.count}枚`
                    : ""}</span
                >
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if flows.length > 0}
        <h3>流れ</h3>
        <ul class="list">
          {#each flows as flow (flow.id)}
            <li>
              <button
                type="button"
                data-flow={flow.id}
                disabled={busy}
                onclick={() => void choose(() => applying.flow(flow))}
              >
                <span class="name">{flow.name}</span>
                <span class="tell"
                  >{flow.steps.map((step) => step.name).join(" → ")}</span
                >
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>閉じる</button>
    </div>
  </div>
</Modal>

<style lang="sass">
  .chooser
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  p
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin: 0

  .muted
    color: var(--c-muted)
    font-size: var(--fs-sm)

  h3
    margin: var(--sp-2) 0 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 600

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

    li
      border-bottom: 1px solid var(--c-border)

  // each a row to press: its name, and what it does or its steps
  .list button
    display: flex
    flex-direction: column
    gap: 2px
    width: 100%
    min-height: 44px
    padding: var(--sp-2)
    border: none
    background: transparent
    color: var(--c-on-surface)
    font: inherit
    text-align: left
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &:disabled
      opacity: 0.5
      cursor: default

  .name
    font-weight: 600
    overflow-wrap: anywhere

  .tell
    display: -webkit-box
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
</style>
