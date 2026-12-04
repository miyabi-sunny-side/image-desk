<script lang="ts">
  // The labels of a few pictures: those they bear, each taken off all of them, and a name typed
  // with the labels there are offered as it is, put on all of them (a name no label has makes
  // one). Putting a label puts the pictures in the album.
  import { tick, untrack } from "svelte";

  import { fetchFinal, type Final } from "./api";
  import { album } from "./album.svelte";
  import Icon from "./Icon.svelte";
  import { borne } from "./labeling";
  import LabelField from "./LabelField.svelte";
  import Modal from "./Modal.svelte";

  let { ids, onclose }: { ids: number[]; onclose: () => void } = $props();

  const pictures = untrack(() => [...ids]);
  /** The pictures as they tell themselves now: their labels with them. */
  let told = $state<Final[]>([]);
  let busy = $state(false);
  let field = $state<HTMLInputElement | undefined>();

  async function load() {
    told = await Promise.all(pictures.map((id) => fetchFinal(id))).catch(
      () => told,
    );
  }

  $effect(() => {
    void load();
    void tick().then(() => field?.focus());
  });

  const bearing = $derived(
    borne(told.map((one) => ({ labels: one.labels ?? [] }))),
  );

  async function put(name: string) {
    busy = true;
    const now = await album.label(pictures, name);
    busy = false;
    if (now.length === pictures.length) {
      told = now;
    } else {
      await load();
    }
  }

  async function takeOff(label: number) {
    if (busy) {
      return;
    }
    busy = true;
    const now = await album.unlabel(pictures, label);
    busy = false;
    if (now.length === pictures.length) {
      told = now;
    } else {
      await load();
    }
    await tick();
    field?.focus();
  }
</script>

<Modal title="ラベル" {onclose}>
  <div class="labels" aria-busy={busy}>
    <p class="muted">
      {pictures.length}枚に貼ります。貼るとアルバムにも入ります
    </p>
    {#if bearing.length > 0}
      <ul class="borne" aria-label="貼ってあるラベル">
        {#each bearing as label (label.id)}
          <li>
            <span class="name">{label.name}</span>
            {#if pictures.length > 1}<span class="count"
                >{label.count}/{pictures.length}</span
              >{/if}
            <button
              class="icon-btn"
              type="button"
              aria-label="「{label.name}」をはがす"
              title="はがす"
              disabled={busy}
              onclick={() => void takeOff(label.id)}
            >
              <Icon name="x" />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <LabelField
      id="label-name"
      label="貼るラベル"
      onchoose={put}
      bind:element={field}
    />
    {#if album.failed !== null}
      <p class="error" role="alert">できませんでした: {album.failed}</p>
    {/if}
    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>閉じる</button>
    </div>
  </div>
</Modal>

<style lang="sass">
  .labels
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  p
    margin: 0

  .muted
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .borne
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)
    margin: 0
    padding: 0
    list-style: none

    li
      display: inline-flex
      align-items: center
      gap: var(--sp-1)
      padding-left: var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      font-size: var(--fs-sm)

    .icon-btn
      width: 28px
      height: 28px

  .count
    color: var(--c-muted)
    font-variant-numeric: tabular-nums

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
</style>
