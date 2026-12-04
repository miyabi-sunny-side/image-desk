<script lang="ts">
  // The labels of a few pictures: those they bear, each taken off all of them, and a name typed
  // with the labels there are offered as it is, put on all of them (a name no label has makes
  // one). Putting a label puts the pictures in the album.
  import { tick, untrack } from "svelte";

  import { Refused, fetchAlbumEntry, type AlbumEntry } from "./api";
  import { album } from "./album.svelte";
  import Icon from "./Icon.svelte";
  import { borne, matching, named } from "./labeling";
  import Modal from "./Modal.svelte";

  let { ids, onclose }: { ids: number[]; onclose: () => void } = $props();

  const pictures = untrack(() => [...ids]);
  let entries = $state<AlbumEntry[]>([]);
  let typed = $state("");
  let at = $state(-1);
  let busy = $state(false);
  let field = $state<HTMLInputElement | undefined>();

  /** What the pictures are known by in the album now: those not in it bear no label. */
  async function load() {
    const read = await Promise.all(
      pictures.map((id) =>
        fetchAlbumEntry(id).catch((error: unknown) => {
          if (error instanceof Refused && error.status === 404) {
            return null;
          }
          throw error;
        }),
      ),
    ).catch((): (AlbumEntry | null)[] => []);
    entries = read.filter((one): one is AlbumEntry => one !== null);
  }

  $effect(() => {
    void load();
    void tick().then(() => field?.focus());
  });

  const bearing = $derived(borne(entries));
  const offered = $derived(matching(album.labels, typed));
  /** Whether what is typed names a label anew. */
  const fresh = $derived(
    typed.trim() !== "" && named(album.labels, typed) === null,
  );
  /** The choices of the list: the labels offered, then one named anew. */
  const choices = $derived([
    ...offered.map((label) => ({ name: label.name, fresh: false })),
    ...(fresh ? [{ name: typed.trim(), fresh: true }] : []),
  ]);
  const open = $derived(choices.length > 0);

  async function put(name: string) {
    if (busy || name.trim() === "") {
      return;
    }
    busy = true;
    await album.label(pictures, name);
    busy = false;
    typed = "";
    at = -1;
    await tick();
    field?.focus();
    await load();
  }

  async function takeOff(label: number) {
    if (busy) {
      return;
    }
    busy = true;
    await album.unlabel(pictures, label);
    busy = false;
    await load();
    await tick();
    field?.focus();
  }

  /** ↓ ↑ go through the choices, Enter puts the one chosen (else what is typed), Esc closes
   * the list before the dialog; an IME that composes keeps every key. */
  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229) {
      return;
    }
    if (event.key === "ArrowDown" && open) {
      event.preventDefault();
      at = Math.min(at + 1, choices.length - 1);
    } else if (event.key === "ArrowUp" && open) {
      event.preventDefault();
      at = Math.max(at - 1, -1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      void put(at >= 0 ? choices[at].name : typed);
    } else if (event.key === "Escape" && open && typed !== "") {
      event.preventDefault();
      typed = "";
      at = -1;
    }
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
    <div class="field">
      <label class="label" for="label-name">貼るラベル</label>
      <input
        id="label-name"
        type="text"
        autocomplete="off"
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={open}
        aria-controls={open ? "label-choices" : undefined}
        aria-activedescendant={open && at >= 0
          ? `label-choice-${at}`
          : undefined}
        maxlength="100"
        bind:value={typed}
        bind:this={field}
        oninput={() => (at = -1)}
        {onkeydown}
      />
      {#if open}
        <ul
          class="choices"
          id="label-choices"
          role="listbox"
          aria-label="ラベルの候補"
        >
          {#each choices as choice, index (choice.name)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <li
              id="label-choice-{index}"
              role="option"
              aria-selected={index === at}
              onpointerdown={(event) => event.preventDefault()}
              onclick={() => void put(choice.name)}
            >
              {#if choice.fresh}
                <span class="fresh">新しく作る</span>
              {/if}
              {choice.name}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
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

  .field
    position: relative
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500

  input
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit

  // the labels offered under the field, as the candidates of a prompt are
  .choices
    margin: 0
    padding: var(--sp-1) 0
    list-style: none
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)

    li
      display: flex
      align-items: center
      gap: var(--sp-2)
      min-height: 36px
      padding: var(--sp-1) var(--sp-3)
      cursor: pointer

      &[aria-selected="true"]
        background: var(--c-hover-1)
        box-shadow: inset 2px 0 0 var(--c-accent)

  .fresh
    color: var(--c-accent)
    font-size: var(--fs-xs)
    font-weight: 600

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
</style>
