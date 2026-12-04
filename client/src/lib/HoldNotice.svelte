<script lang="ts">
  // While anyone holds the queue: who, why and until when, each lifted from here. What is being
  // drawn goes to its end; what is asked for waits.
  import { feed } from "./feed.svelte";
  import { holding } from "./holding.svelte";
  import { untilText } from "./tools";

  let now = $state(Date.now());

  // the time left is told against a clock that moves
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });
</script>

{#if feed.holds.length > 0}
  <div class="hold-notice" role="status" data-held>
    <p class="head">
      待機列を止めています。止めている間は、頼んだ絵を描き始めません
    </p>
    <ul>
      {#each feed.holds as hold (hold.by)}
        <li>
          <span class="who">
            <span class="by">{hold.by}</span>
            <span class="about"
              >{hold.reason}・{untilText(hold.until_unix, now)}</span
            >
          </span>
          <button
            class="btn small"
            type="button"
            disabled={holding.busy}
            aria-label="「{hold.by}」の停止を解除"
            onclick={() => void holding.release(hold.by)}>解除</button
          >
        </li>
      {/each}
    </ul>
    {#if holding.failed !== null}
      <p class="error" role="alert">できませんでした: {holding.failed}</p>
    {/if}
  </div>
{/if}

<style lang="sass">
  // a notice of the queue, as that of ComfyUI out of reach: told in the accent, quietly
  .hold-notice
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    background: var(--c-accent-subtle)
    font-size: var(--fs-sm)

  p
    margin: 0

  .head
    font-weight: 600

  ul
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    margin: 0
    padding: 0
    list-style: none

  li
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .who
    display: flex
    flex-wrap: wrap
    gap: 0 var(--sp-2)
    min-width: 0
    overflow-wrap: anywhere

  .by
    font-weight: 600

  .small
    flex-shrink: 0
    padding: var(--sp-1) var(--sp-2)
    font-size: var(--fs-sm)

  .error
    color: var(--c-danger)
</style>
