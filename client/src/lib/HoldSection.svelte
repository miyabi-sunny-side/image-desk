<script lang="ts">
  // The queue held from the page, for a while or until it is lifted, with why; and the holds
  // there are (of others too), each lifted here.
  import { tick } from "svelte";

  import { feed } from "./feed.svelte";
  import { holding, PAGE_BY } from "./holding.svelte";
  import { untilText } from "./tools";

  /** How long a hold lasts, in minutes: null until it is lifted. */
  const SPANS: { label: string; minutes: number | null }[] = [
    { label: "15分", minutes: 15 },
    { label: "30分", minutes: 30 },
    { label: "1時間", minutes: 60 },
    { label: "2時間", minutes: 120 },
    { label: "4時間", minutes: 240 },
    { label: "解除するまで", minutes: null },
  ];

  let reason = $state("");
  let span = $state("30");
  let error = $state<string | null>(null);
  const mine = $derived(feed.holds.some((hold) => hold.by === PAGE_BY));

  /** Lifts the hold of `by`; its button gone, the keys go on to holding it again. */
  async function lift(by: string) {
    if (await holding.release(by)) {
      await tick();
      document.getElementById("hold-reason")?.focus();
    }
  }

  async function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    error = null;
    if (reason.trim() === "") {
      error = "理由を書いてください";
      document.getElementById("hold-reason")?.focus();
      return;
    }
    if (await holding.hold(reason, span === "" ? null : Number(span))) {
      reason = "";
      // the keys go on to the hold made, to lift it
      await tick();
      document
        .querySelector<HTMLElement>(
          `.hold [aria-label="「${PAGE_BY}」の停止を解除"]`,
        )
        ?.focus();
    }
  }
</script>

<section class="hold" aria-labelledby="hold-title">
  <h2 id="hold-title">待機列</h2>
  {#if feed.holds.length === 0}
    <p class="state">
      動いています。止めると、描いている絵の後は、解除するまで次を描き始めません
    </p>
  {:else}
    <ul class="holds">
      {#each feed.holds as hold (hold.by)}
        <li>
          <span class="who">
            <span class="by">{hold.by}</span>
            <span class="about"
              >{hold.reason}・{untilText(hold.until_unix, Date.now())}</span
            >
          </span>
          <button
            class="btn"
            type="button"
            disabled={holding.busy}
            aria-label="「{hold.by}」の停止を解除"
            onclick={() => void lift(hold.by)}>解除</button
          >
        </li>
      {/each}
    </ul>
  {/if}
  <form {onsubmit} novalidate>
    <div class="fields">
      <div class="field reason">
        <label class="label" for="hold-reason">止める理由</label>
        <input
          id="hold-reason"
          type="text"
          autocomplete="off"
          maxlength="120"
          bind:value={reason}
          aria-invalid={error === null ? undefined : "true"}
          aria-describedby={error === null ? undefined : "hold-reason-error"}
        />
      </div>
      <div class="field">
        <label class="label" for="hold-span">長さ</label>
        <select id="hold-span" bind:value={span}>
          {#each SPANS as one (one.label)}
            <option value={one.minutes === null ? "" : String(one.minutes)}
              >{one.label}</option
            >
          {/each}
        </select>
      </div>
    </div>
    {#if error !== null}
      <p class="error" id="hold-reason-error">{error}</p>
    {/if}
    <div class="row">
      <button
        class="btn"
        type="submit"
        disabled={holding.busy}
        aria-busy={holding.busy}
      >
        {#if holding.busy}<span class="spinner" aria-hidden="true"
          ></span>{/if}{mine ? "止め直す" : "止める"}
      </button>
    </div>
  </form>
  {#if holding.failed !== null}
    <p class="error" role="alert">できませんでした: {holding.failed}</p>
  {/if}
</section>

<style lang="sass">
  .hold
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  h2
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

  p
    margin: 0

  .state
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .holds
    display: flex
    flex-direction: column
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

    li
      display: flex
      align-items: center
      justify-content: space-between
      gap: var(--sp-2)
      padding: var(--sp-2) 0
      border-bottom: 1px solid var(--c-border)
      font-size: var(--fs-sm)

  .who
    display: flex
    flex-wrap: wrap
    gap: 0 var(--sp-2)
    min-width: 0
    overflow-wrap: anywhere

  .by
    font-weight: 600

  .about
    color: var(--c-muted)

  form
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .fields
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

    &.reason
      flex: 1 1 240px

  .label
    font-size: var(--fs-md)
    font-weight: 500

  input, select
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
