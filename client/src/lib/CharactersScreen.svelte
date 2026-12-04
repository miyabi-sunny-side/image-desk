<script lang="ts">
  // The characters: listed the last changed first, each with its first picture and how many it
  // holds, changed or let go of (its pictures stay on the shelf), and new ones kept.
  import { tick } from "svelte";

  import {
    deleteCharacter,
    fetchCharacters,
    finalSmall,
    type Character,
  } from "./api";
  import CharacterEditor from "./CharacterEditor.svelte";
  import ConfirmModal from "./ConfirmModal.svelte";
  import Icon from "./Icon.svelte";
  import { sending } from "./sending.svelte";
  import { onDate } from "./words";

  let characters = $state<Character[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  /** The character being changed, null for a new one. */
  let editing = $state<Character | null | undefined>(undefined);
  let removing = $state<Character | null>(null);
  let failed = $state<string | null>(null);

  async function load() {
    try {
      characters = await fetchCharacters();
      reading = "ready";
    } catch {
      reading = "error";
    }
  }

  $effect(() => {
    void load();
  });

  /** Puts the keys on `control` of the row of character `id`, else on the button of a new one. */
  async function focusRow(id: number | null, control = "data-edit") {
    await tick();
    const row =
      id === null
        ? null
        : document.querySelector<HTMLElement>(
            `[data-character="${id}"] [${control}]`,
          );
    (
      row ?? document.querySelector<HTMLElement>("[data-new-character]")
    )?.focus();
  }

  async function closed(saved: Character | null, was: Character | null) {
    editing = undefined;
    if (saved !== null) {
      await load();
    }
    await focusRow(saved?.id ?? was?.id ?? null);
  }

  async function remove(character: Character) {
    removing = null;
    failed = null;
    const index = characters.findIndex((one) => one.id === character.id);
    try {
      await deleteCharacter(character.id);
      await load();
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
    await focusRow(
      characters[Math.min(index, characters.length - 1)]?.id ?? null,
    );
  }
</script>

<section class="characters" aria-labelledby="characters-title">
  <div class="head">
    <h1 id="characters-title">キャラクター</h1>
    <button
      class="btn"
      type="button"
      data-new-character
      onclick={() => (editing = null)}
    >
      <Icon name="plus" />新しいキャラクター
    </button>
  </div>
  {#if failed !== null}
    <p class="error" role="alert">できませんでした: {failed}</p>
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
  {:else if characters.length === 0}
    <p class="state-line">
      キャラクターはまだありません。棚で絵を選んで「キャラクターにする」か、ここで作れます
    </p>
  {:else}
    <ul class="list">
      {#each characters as character (character.id)}
        {@const first = character.pictures[0]}
        <li data-character={character.id}>
          {#if first === undefined}
            <span class="picture none">絵なし</span>
          {:else}
            <img
              class="picture checker"
              src={finalSmall(first.id)}
              alt=""
              loading="lazy"
            />
          {/if}
          <div class="text">
            <p class="name">
              {character.name}{#if character.reading !== null}<span
                  class="reading">{character.reading}</span
                >{/if}
            </p>
            <p class="about">
              <span>{character.pictures.length}枚</span>
              <span>{onDate(character.updated)}</span>
            </p>
            {#if character.memo !== ""}
              <p class="memo">{character.memo}</p>
            {/if}
          </div>
          {#if sending.on}
            <button
              class="icon-btn"
              type="button"
              data-send
              aria-label="「{character.name}」の束を video-desk へ送る"
              title="video-desk へ送る"
              disabled={character.pictures.length === 0}
              onclick={() =>
                sending.open({
                  character: character.id,
                  name: character.name,
                })}
            >
              <Icon name="send" />
            </button>
          {/if}
          <button
            class="icon-btn"
            type="button"
            data-edit
            aria-label="「{character.name}」を変える"
            title="変える"
            onclick={() => (editing = character)}
          >
            <Icon name="pencil" />
          </button>
          <button
            class="icon-btn"
            type="button"
            data-remove
            aria-label="「{character.name}」を消す"
            title="消す"
            onclick={() => (removing = character)}
          >
            <Icon name="trash" />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if editing !== undefined}
  {@const was = editing}
  <CharacterEditor
    character={was}
    onclose={(saved) => void closed(saved, was)}
  />
{/if}

{#if removing !== null}
  {@const character = removing}
  <ConfirmModal
    title="キャラクターを消す"
    message={`「${character.name}」を消します。絵は棚に残ります。`}
    action="消す"
    onconfirm={() => void remove(character)}
    onclose={() => {
      // read before the dialog goes, with what it holds
      const id = character.id;
      removing = null;
      void focusRow(id, "data-remove");
    }}
  />
{/if}

<style lang="sass">
  .characters
    display: flex
    flex-direction: column
    gap: var(--sp-4)
    width: 100%
    max-width: 720px
    margin: 0 auto

  .head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)

  .head .btn
    display: inline-flex
    flex-shrink: 0
    align-items: center
    gap: var(--sp-1)

  h1
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600
    line-height: 1.3

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

  li
    display: flex
    align-items: center
    gap: var(--sp-1)
    padding: var(--sp-3) 0
    border-bottom: 1px solid var(--c-border)

  .picture
    flex-shrink: 0
    width: 64px
    height: 64px
    margin-right: var(--sp-2)
    object-fit: cover
    border-radius: var(--radius-sm)

  .none
    display: flex
    background: var(--c-wash-base)
    align-items: center
    justify-content: center
    color: var(--c-muted)
    font-size: var(--fs-xs)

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

  .about
    display: flex
    gap: var(--sp-3)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

  .memo
    display: -webkit-box
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 1
    line-clamp: 1
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .icon-btn:disabled
    opacity: 0.5
    cursor: default

  .state-line
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
