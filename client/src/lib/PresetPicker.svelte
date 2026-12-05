<script lang="ts">
  // Preset picker modal: browse and search prompt sets and characters by category, toggling
  // multiple items into the active prompt without closing until the user is done.
  import { tick } from "svelte";

  import {
    fetchCharacters,
    fetchSets,
    finalSmall,
    seedSets,
    type Character,
    type PromptSet,
  } from "./api";
  import Modal from "./Modal.svelte";
  import {
    PICKER_TABS,
    categoryLabel,
    characterPrompt,
    hasBuiltInPresets,
    hasPreset,
    matchesQuery,
    type PresetTab,
  } from "./presets";
  import { go } from "./router.svelte";
  import Segments from "./Segments.svelte";

  let {
    prompt,
    family = null,
    mode = "gacha",
    inputs,
    note = null,
    onapply,
    onbringCharacter,
    onclose,
  }: {
    /** Current value of the target prompt field. */
    prompt: string;
    /** Model family for selecting character tags vs. description. */
    family?: string | null;
    mode?: "gacha" | "edit";
    /** Picture IDs already in the edit inputs, when in edit mode. */
    inputs?: readonly number[];
    /** Status note from the host edit form (for example, picture limit messages). */
    note?: string | null;
    /** Toggles `body` in the target prompt field via `write()`. */
    onapply: (body: string) => void;
    /** Brings a character's reference pictures into the edit inputs. */
    onbringCharacter?: (character: Character) => void;
    onclose: () => void;
  } = $props();

  let sets = $state<PromptSet[]>([]);
  let characters = $state<Character[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  let tab = $state<PresetTab>("all");
  let query = $state("");
  let withPictures = $state(true);
  let seeding = $state(false);
  let seedError = $state<string | null>(null);
  let broughtIds = $state<number[]>([]);
  let appliedFeedback = $state<string | null>(null);

  async function load() {
    reading = "loading";
    try {
      const [loadedSets, loadedCharacters] = await Promise.all([
        fetchSets(),
        fetchCharacters(),
      ]);
      sets = loadedSets;
      characters = loadedCharacters;
      reading = "ready";
    } catch {
      reading = "error";
    }
  }

  $effect(() => {
    void load();
  });

  const showCharacters = $derived(tab === "all" || tab === "character");

  const visibleCharacters = $derived(
    showCharacters
      ? characters.filter((character) =>
          matchesQuery(query, [
            character.name,
            character.reading,
            character.tags,
            character.description,
          ]),
        )
      : [],
  );

  const visibleSets = $derived(
    sets.filter(
      (set) =>
        (tab === "all" || set.category === tab) &&
        matchesQuery(query, [set.label, set.reading, set.body]),
    ),
  );

  const hasPicturesOption = $derived(
    mode === "edit" &&
      showCharacters &&
      characters.some((character) => character.pictures.length > 0),
  );

  const categoryEmpty = $derived(
    reading === "ready" &&
      query.trim() === "" &&
      visibleCharacters.length === 0 &&
      visibleSets.length === 0,
  );

  const searchEmpty = $derived(
    reading === "ready" &&
      query.trim() !== "" &&
      visibleCharacters.length === 0 &&
      visibleSets.length === 0,
  );

  async function importDefaults() {
    if (seeding) {
      return;
    }
    seeding = true;
    seedError = null;
    try {
      await seedSets();
      sets = await fetchSets();
    } catch (error) {
      seedError = error instanceof Error ? error.message : String(error);
    } finally {
      seeding = false;
    }
  }

  const inputSet = $derived(inputs === undefined ? null : new Set(inputs));
  const feedback = $derived(note ?? appliedFeedback);

  function picturesApplied(character: Character): boolean {
    if (character.pictures.length === 0) {
      return false;
    }
    if (inputSet !== null) {
      return character.pictures.every((picture) => inputSet.has(picture.id));
    }
    return broughtIds.includes(character.id);
  }

  function openSetsScreen() {
    onclose();
    go("sets");
  }

  function openCharactersScreen() {
    onclose();
    go("characters");
  }

  async function toggleCharacter(character: Character, event: MouseEvent) {
    const trigger = event.currentTarget as HTMLButtonElement | null;
    const body = characterPrompt(character, family);
    const already = body !== "" && hasPreset(prompt, body);
    const picturesOnly =
      body === "" && mode === "edit" && character.pictures.length > 0;
    if (body !== "") {
      onapply(body);
    }
    if (
      !already &&
      mode === "edit" &&
      withPictures &&
      character.pictures.length > 0
    ) {
      onbringCharacter?.(character);
      if (!broughtIds.includes(character.id)) {
        broughtIds = [...broughtIds, character.id];
      }
      if (picturesOnly) {
        appliedFeedback = `「${character.name}」の参照画像を入力へ入れました`;
      }
    }
    if (picturesOnly) {
      await tick();
      if (trigger?.disabled && document.activeElement === document.body) {
        document
          .getElementById("preset-search")
          ?.focus({ preventScroll: true });
      }
    }
  }
</script>

<Modal title="プリセット" size="wide" {onclose}>
  {#snippet footer()}
    {#if tab === "character"}
      <button class="btn" type="button" onclick={openCharactersScreen}>
        キャラクター画面を開く
      </button>
    {:else}
      <button class="btn" type="button" onclick={openSetsScreen}>
        プロンプトセット画面を開く
      </button>
    {/if}
    <button class="btn primary" type="button" onclick={onclose}>完了</button>
  {/snippet}

  <div class="picker">
    <div class="controls">
      <div class="tabs">
        <Segments
          kind="tabs"
          label="プリセットのカテゴリ"
          options={PICKER_TABS}
          value={tab}
          onchoose={(value) => (tab = value)}
        />
      </div>
      <div class="search-row">
        <label class="sr-only" for="preset-search">プリセットを検索</label>
        <input
          id="preset-search"
          type="search"
          placeholder="ラベル・読み・本文で検索"
          autocomplete="off"
          data-autofocus
          bind:value={query}
        />
      </div>
      {#if hasPicturesOption}
        <label class="with-pictures">
          <input type="checkbox" bind:checked={withPictures} />
          参照画像も入力へ入れる
        </label>
      {/if}
    </div>

    {#if seedError !== null}
      <p class="error" role="alert">取り込めませんでした: {seedError}</p>
    {/if}
    {#if feedback !== null}
      <p class="feedback" role="status">{feedback}</p>
    {/if}

    {#if reading === "loading"}
      <p class="state" role="status">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if reading === "error"}
      <p class="state error" role="alert">
        読み込めませんでした
        <button class="btn compact" type="button" onclick={() => void load()}>
          再試行
        </button>
      </p>
    {:else if categoryEmpty}
      <div class="empty">
        <p class="state">
          {tab === "character"
            ? "キャラクターはまだありません。"
            : sets.length === 0
              ? "プリセットはまだありません。"
              : "このカテゴリのプリセットはまだありません。"}
        </p>
        {#if hasBuiltInPresets(tab)}
          <div class="empty-actions">
            <button
              class="btn"
              type="button"
              data-seed-presets
              disabled={seeding}
              aria-busy={seeding}
              onclick={() => void importDefaults()}
            >
              {#if seeding}<span class="spinner" aria-hidden="true"
                ></span>{/if}定番プリセットを取り込む
            </button>
          </div>
        {/if}
      </div>
    {:else if searchEmpty}
      <p class="state">一致するプリセットはありません</p>
    {:else}
      <ul class="list">
        {#each visibleCharacters as character (character.id)}
          {@const body = characterPrompt(character, family)}
          {@const inserted = body !== "" && hasPreset(prompt, body)}
          {@const picturesOnly =
            body === "" && mode === "edit" && character.pictures.length > 0}
          {@const imagesAdded = picturesOnly && picturesApplied(character)}
          {@const first = character.pictures[0]}
          {@const canInsert = body !== "" || (picturesOnly && withPictures)}
          <li class="row" data-preset-character={character.id}>
            {#if first === undefined}
              <span class="thumb none" aria-hidden="true"></span>
            {:else}
              <img
                class="thumb checker"
                src={finalSmall(first.id)}
                alt=""
                loading="lazy"
              />
            {/if}
            <div class="info">
              <p class="head">
                <span class="mark">[キャラ]</span>
                <span class="name">{character.name}</span>
                {#if character.reading !== null}
                  <span class="reading">{character.reading}</span>
                {/if}
                {#if mode === "edit" && character.pictures.length > 0}
                  <span class="badge">参照 {character.pictures.length}枚</span>
                {/if}
              </p>
              {#if body !== ""}
                <p class="preview">{body}</p>
              {:else}
                <p class="preview">描写テキストなし</p>
              {/if}
            </div>
            <button
              class="btn compact toggle"
              type="button"
              aria-pressed={picturesOnly ? undefined : inserted}
              disabled={!canInsert || imagesAdded}
              onclick={(event) => void toggleCharacter(character, event)}
            >
              {#if picturesOnly}
                {imagesAdded ? "追加済み" : "画像を入れる"}
              {:else}
                {inserted ? "解除" : "挿入"}
              {/if}
            </button>
          </li>
        {/each}

        {#each visibleSets as set (set.id)}
          {@const inserted = hasPreset(prompt, set.body)}
          <li class="row" data-preset-set={set.id}>
            <div class="info">
              <p class="head">
                <span class="name">{set.label}</span>
                {#if set.reading !== null}
                  <span class="reading">{set.reading}</span>
                {/if}
                <span class="badge">{categoryLabel(set.category)}</span>
              </p>
              <p class="preview">{set.body}</p>
            </div>
            <button
              class="btn compact toggle"
              type="button"
              aria-pressed={inserted}
              onclick={() => onapply(set.body)}
            >
              {inserted ? "解除" : "挿入"}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</Modal>

<style lang="sass">
  .picker
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .controls
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .tabs
    display: flex
    overflow-x: auto

  .search-row
    display: flex

    input
      width: 100%
      min-height: 44px
      padding: var(--sp-2) var(--sp-3)
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-sm)
      background: var(--c-input)
      color: var(--c-on-surface)
      font: inherit

      &:focus-visible
        border-color: var(--c-accent)

  .sr-only
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap

  .with-pictures
    display: inline-flex
    align-items: center
    gap: var(--sp-2)
    font-size: var(--fs-sm)
    color: var(--c-on-surface)
    cursor: pointer

  .state
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

    &.error
      color: var(--c-danger)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .feedback
    margin: 0
    color: var(--c-accent-text)
    font-size: var(--fs-sm)

  .empty
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    padding: var(--sp-3) 0

  .empty-actions
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

  .row
    display: flex
    align-items: center
    gap: var(--sp-3)
    padding: var(--sp-2) 0
    border-bottom: 1px solid var(--c-border-subtle)

  .thumb
    flex-shrink: 0
    width: 48px
    height: 48px
    object-fit: cover
    border-radius: var(--radius-sm)

  .none
    background: var(--c-wash-base)

  .info
    flex: 1
    min-width: 0
    display: flex
    flex-direction: column
    gap: 2px

  .head
    display: flex
    flex-wrap: wrap
    align-items: baseline
    gap: var(--sp-2)
    margin: 0

  .mark
    flex-shrink: 0
    color: var(--c-accent-text)
    font-size: var(--fs-xs)
    font-weight: 600

  .name
    font-weight: 600
    overflow-wrap: anywhere

  .reading
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .badge
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .preview
    display: -webkit-box
    margin: 0
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .toggle
    flex-shrink: 0
    min-width: 64px

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-text)
      font-weight: 600
</style>
