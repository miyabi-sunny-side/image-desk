<script lang="ts">
  // Pictures of the shelf, or a character's, handed on to video-desk under a label of its own,
  // chosen from its labels (the one chosen last at first); what came of each picture is told
  // after, the failures with why. While video-desk cannot be asked, why is told, and nothing
  // else of the page waits for it.
  import { tick, untrack } from "svelte";

  import {
    Refused,
    fetchVideoDeskLabels,
    finalSmall,
    sendToVideoDesk,
  } from "./api";
  import {
    chosenLabel,
    outcome,
    reason,
    summary,
    type Label,
    type Sent,
  } from "./handing";
  import Modal from "./Modal.svelte";
  import { sending, type Handed } from "./sending.svelte";

  let { handed, onclose }: { handed: Handed; onclose: () => void } = $props();

  const what = untrack(() => handed);
  let labels = $state<Label[]>([]);
  let label = $state<string | null>(null);
  let reading = $state<"loading" | "ready" | "error">("loading");
  let unreached = $state<string | null>(null);
  let busy = $state(false);
  let failed = $state<string | null>(null);
  let sent = $state<Sent[] | null>(null);
  let holder = $state<HTMLElement | undefined>();

  async function load() {
    reading = "loading";
    unreached = null;
    try {
      labels = await fetchVideoDeskLabels();
      label = chosenLabel(labels, sending.kept);
      reading = "ready";
    } catch (error) {
      unreached =
        error instanceof Error ? reason(error.message) : String(error);
      reading = "error";
    }
    // the keys, in the dialog before the labels came, go on to them
    await tick();
    const dialog = holder?.closest<HTMLElement>("[role=dialog]");
    if (
      document.activeElement === document.body ||
      dialog?.contains(document.activeElement) === true
    ) {
      holder
        ?.querySelector<HTMLElement>(
          reading === "ready" ? "#send-label" : "[data-retry]",
        )
        ?.focus();
    }
  }

  $effect(() => {
    void load();
  });

  async function send() {
    if (busy || label === null) {
      return;
    }
    busy = true;
    failed = null;
    sending.keep(label);
    try {
      const answer = await sendToVideoDesk({
        label,
        ...(what.character === undefined
          ? { pictures: what.pictures }
          : { character: what.character }),
      });
      sent = answer.sent;
    } catch (error) {
      failed = `送れませんでした: ${
        error instanceof Refused || error instanceof Error
          ? reason(error.message)
          : String(error)
      }`;
    } finally {
      busy = false;
    }
    await tick();
    holder?.querySelector<HTMLElement>("[data-done]")?.focus();
  }

  const count = $derived(
    what.character === undefined ? `${what.pictures.length}枚` : null,
  );
</script>

<Modal title="video-desk へ送る" {onclose}>
  <div class="send" bind:this={holder}>
    <p class="lead">
      {#if what.character !== undefined}
        キャラクター「{what.name}」の束を送ります
      {:else}
        {count}を送ります
      {/if}
    </p>
    {#if reading === "loading"}
      <p class="muted" role="status">
        <span class="spinner" aria-hidden="true"></span>ラベルを読み込み中…
      </p>
    {:else if reading === "error"}
      <p class="error" role="alert">ラベルを取れません: {unreached}</p>
      <button class="btn" type="button" data-retry onclick={() => void load()}
        >再試行</button
      >
    {:else if labels.length === 0}
      <p class="muted">video-desk にラベルがありません</p>
    {:else}
      <div class="field">
        <label class="label" for="send-label">送り先のラベル</label>
        <select id="send-label" bind:value={label} disabled={busy}>
          {#each labels as one (one.id)}
            <option value={one.id}>{one.name}</option>
          {/each}
        </select>
      </div>
      <button
        class="btn primary"
        type="button"
        disabled={busy || label === null}
        aria-busy={busy}
        onclick={() => void send()}
      >
        {#if busy}<span class="spinner" aria-hidden="true"></span>{/if}送る
      </button>
    {/if}
    {#if failed !== null}
      <p class="error" role="alert">{failed}</p>
    {/if}
    {#if sent !== null}
      <p class="summary" role="status">{summary(sent)}</p>
      <ul class="results">
        {#each sent as one, index (index)}
          {@const told = outcome(one)}
          <li data-sent={one.picture} class:failed={told.failed}>
            <img
              class="checker"
              src={finalSmall(one.picture)}
              alt=""
              loading="lazy"
            />
            <span class="text">{index + 1}枚目: {told.text}</span>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="actions">
      <button class="btn" type="button" data-done onclick={onclose}
        >閉じる</button
      >
    </div>
  </div>
</Modal>

<style lang="sass">
  .send
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  p
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin: 0

  .lead, .summary
    font-size: var(--fs-md)

  .muted
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500

  select
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit

  // each picture with what came of it, a failure in the color of one
  .results
    display: flex
    flex-direction: column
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
      font-size: var(--fs-sm)

      &.failed
        color: var(--c-danger)

    img
      flex-shrink: 0
      width: 40px
      height: 40px
      object-fit: cover
      border-radius: var(--radius-sm)

  .text
    min-width: 0
    overflow-wrap: anywhere

  .actions
    display: flex
    justify-content: flex-end
</style>
