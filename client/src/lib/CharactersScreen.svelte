<script lang="ts">
  // The characters: listed the last changed first, each with its first picture and how many it
  // holds, changed or let go of (its pictures stay on the shelf), and new ones kept.
  import { tick } from "svelte";

  import {
    deleteCharacter,
    fetchCharacters,
    fetchModels3d,
    finalSmall,
    type Character,
    type Model3d,
  } from "./api";
  import CharacterEditor from "./CharacterEditor.svelte";
  import ConfirmModal from "./ConfirmModal.svelte";
  import Icon from "./Icon.svelte";
  import { openModels3dForCharacter } from "./router.svelte";
  import { onDate } from "./words";

  let title = $state<HTMLElement | undefined>();
  let characters = $state<Character[]>([]);
  let linkedModels = $state<Model3d[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  /** The character being changed, null for a new one. */
  let editing = $state<Character | null | undefined>(undefined);
  let removing = $state<Character | null>(null);
  let failed = $state<string | null>(null);

  async function load() {
    try {
      const [chars, m3d] = await Promise.all([
        fetchCharacters(),
        fetchModels3d().catch(() => [] as Model3d[]),
      ]);
      characters = chars;
      linkedModels = m3d;
      reading = "ready";
    } catch {
      reading = "error";
    }
  }

  $effect(() => {
    title?.focus({ preventScroll: true });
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

<section class="screen characters" aria-labelledby="characters-title">
  <div class="screen-bar">
    <h1 id="characters-title" tabindex="-1" bind:this={title}>キャラクター</h1>
    <div class="end">
      <button
        class="btn primary compact"
        type="button"
        data-new-character
        onclick={() => (editing = null)}
      >
        <Icon name="plus" />新しいキャラクター
      </button>
    </div>
  </div>
  {#if failed !== null}
    <p class="msg error" role="alert">できませんでした: {failed}</p>
  {/if}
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
  {:else if characters.length === 0}
    <p class="msg">
      キャラクターはまだありません。棚で絵を選んで「キャラクターにする」か、ここで作れます
    </p>
  {:else}
    <ul class="card lines">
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
            <p class="meta">
              <span>{character.pictures.length}枚</span>
              {#if linkedModels.some((m) => m.character_id === character.id)}
                <a
                  href="/models-3d?character_id={character.id}"
                  data-character-models3d
                  onclick={(event) => {
                    if (
                      event.button !== 0 ||
                      event.ctrlKey ||
                      event.metaKey ||
                      event.shiftKey ||
                      event.altKey
                    ) {
                      return;
                    }
                    event.preventDefault();
                    openModels3dForCharacter(character.id);
                  }}
                >
                  3Dモデル {linkedModels.filter(
                    (m) => m.character_id === character.id,
                  ).length}件
                </a>
              {/if}
              <span>{onDate(character.updated)}</span>
            </p>
            {#if character.memo !== ""}
              <p class="memo">{character.memo}</p>
            {/if}
          </div>
          <div class="actions">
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
              class="icon-btn danger"
              type="button"
              data-remove
              aria-label="「{character.name}」を消す"
              title="消す"
              onclick={() => (removing = character)}
            >
              <Icon name="trash" />
            </button>
          </div>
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
  .picture
    flex-shrink: 0
    width: 64px
    height: 64px
    object-fit: cover
    border-radius: var(--radius-sm)

  .none
    display: flex
    background: var(--c-wash-base)
    align-items: center
    justify-content: center
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .memo
    display: -webkit-box
    margin: 0
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 1
    line-clamp: 1
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
