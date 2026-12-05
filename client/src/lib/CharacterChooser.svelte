<script lang="ts">
  // The characters to choose one of: to add pictures of the shelf to, or to put the pictures
  // of into an edit. Each tells its first picture, its name and what choosing it does.
  import { tick } from "svelte";

  import { fetchCharacters, finalSmall, type Character } from "./api";
  import Modal from "./Modal.svelte";

  let {
    title,
    lead,
    tell,
    oncreate,
    onchoose,
    onclose,
  }: {
    title: string;
    /** What choosing one does, told above them. */
    lead: string;
    /** What choosing `character` does to it, told under its name. */
    tell: (character: Character) => string;
    /** Makes a new character instead, where that is offered. */
    oncreate?: () => void;
    onchoose: (character: Character) => void;
    onclose: () => void;
  } = $props();

  let characters = $state<Character[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  let holder = $state<HTMLElement | undefined>();

  async function load() {
    reading = "loading";
    try {
      characters = await fetchCharacters();
      reading = "ready";
    } catch {
      reading = "error";
    }
    // the keys, put in the dialog before the characters came, go on to the first of them
    await tick();
    const dialog = holder?.closest<HTMLElement>("[role=dialog]");
    if (
      document.activeElement === null ||
      document.activeElement === document.body ||
      dialog?.contains(document.activeElement) === true
    ) {
      holder?.querySelector<HTMLElement>("[data-character]")?.focus();
    }
  }

  $effect(() => {
    void load();
  });
</script>

<Modal {title} {onclose}>
  <div class="chooser" bind:this={holder}>
    <p class="muted">{lead}</p>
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
    {:else if characters.length === 0}
      <p class="muted">キャラクターはまだありません</p>
    {:else}
      <ul class="list">
        {#each characters as character, index (character.id)}
          {@const first = character.pictures[0]}
          <li>
            <button
              type="button"
              data-character={character.id}
              data-autofocus={index === 0 ? true : undefined}
              onclick={() => onchoose(character)}
            >
              {#if first === undefined}
                <span class="none" aria-hidden="true"></span>
              {:else}
                <img
                  class="checker"
                  src={finalSmall(first.id)}
                  alt=""
                  loading="lazy"
                />
              {/if}
              <span class="text">
                <span class="name">{character.name}</span>
                <span class="tell">{tell(character)}</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="actions">
      {#if oncreate !== undefined}
        <button class="btn" type="button" data-create onclick={oncreate}>
          新しいキャラクターにする
        </button>
      {/if}
      <button class="btn" type="button" onclick={onclose}>閉じる</button>
    </div>
  </div>
</Modal>

<style lang="sass">
  .chooser
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  p
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin: 0

  .muted
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

    li
      border-bottom: 1px solid var(--c-border)

  // each character a row to press: its first picture, its name and what choosing it does
  .list button
    display: flex
    align-items: center
    gap: var(--sp-3)
    width: 100%
    min-height: 64px
    padding: var(--sp-2)
    border: none
    background: transparent
    color: var(--c-on-surface)
    font: inherit
    text-align: left
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

  img, .none
    flex-shrink: 0
    width: 48px
    height: 48px
    object-fit: cover
    border-radius: var(--radius-sm)

  .none
    background: var(--c-wash-base)

  .text
    display: flex
    flex-direction: column
    gap: 2px
    min-width: 0

  .name
    overflow-wrap: anywhere
    font-weight: 600

  .tell
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .actions
    display: flex
    flex-wrap: wrap
    justify-content: flex-end
    gap: var(--sp-2)
</style>
