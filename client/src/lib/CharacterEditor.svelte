<script lang="ts">
  // A character kept or changed: its name and reading, the pictures of the shelf that show
  // them in the order they are used, each with its role, the prompt of tags and the
  // description that draw them (written with the candidates as a prompt is), and a memo. A
  // name another character has is refused, and told so.
  import { tick, untrack } from "svelte";

  import {
    Refused,
    changeCharacter,
    createCharacter,
    fetchModels3d,
    finalSmall,
    type Character,
    type Model3d,
  } from "./api";
  import { appended, type Picked } from "./characters";
  import { edit } from "./edit.svelte";
  import { moved, taken } from "./edits";
  import Icon from "./Icon.svelte";
  import { arranging } from "./keys";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import { kept } from "./prompting";
  import PromptField from "./PromptField.svelte";
  import {
    openModels3dForCharacter,
    openPoseEditorWithModel,
  } from "./router.svelte";
  import ShelfPicker from "./ShelfPicker.svelte";

  let {
    character = null,
    pictures: given = [],
    onclose,
  }: {
    /** The character changed, null for a new one. */
    character?: Character | null;
    /** The pictures of the shelf a new one begins with, in their order. */
    pictures?: readonly number[];
    /** Closes it; `saved` the character kept, if one was. */
    onclose: (saved: Character | null) => void;
  } = $props();

  // what the dialog begins with, not followed afterwards
  const start = untrack(() => ({ character, given }));
  let name = $state(start.character?.name ?? "");
  let reading = $state(start.character?.reading ?? "");
  let tags = $state(start.character?.tags ?? "");
  let description = $state(start.character?.description ?? "");
  let memo = $state(start.character?.memo ?? "");
  let bundle = $state<Picked[]>(
    start.character?.pictures.map(({ id, role }) => ({ id, role })) ??
      start.given.map((id) => ({ id, role: "" })),
  );
  let errors = $state<{ name?: string; reading?: string }>({});
  let failed = $state<string | null>(null);
  let saving = $state(false);
  let picking = $state(false);
  let list = $state<HTMLElement | undefined>();
  let linkedModels = $state<Model3d[]>([]);
  let modelsLoading = $state(start.character !== null);

  $effect(() => {
    void tick().then(() => document.getElementById("character-name")?.focus());
  });

  $effect(() => {
    const charId = start.character?.id;
    if (charId === undefined) {
      return;
    }
    let cancelled = false;
    modelsLoading = true;
    void fetchModels3d(charId)
      .then((items) => {
        if (!cancelled) {
          linkedModels = items;
        }
      })
      .catch(() => {
        if (!cancelled) {
          linkedModels = [];
        }
      })
      .finally(() => {
        if (!cancelled) {
          modelsLoading = false;
        }
      });
    return () => {
      cancelled = true;
    };
  });

  function modelStateLabel(state: string): string {
    switch (state) {
      case "waiting":
        return "待機中";
      case "meshing":
        return "メッシュ生成中";
      case "rigging":
        return "リギング中";
      case "ready":
        return "利用可能";
      case "failed":
        return "失敗";
      case "cancelled":
        return "中止";
      default:
        return state;
    }
  }

  function openInModels3d() {
    if (start.character === null) {
      return;
    }
    const id = start.character.id;
    onclose(null);
    openModels3dForCharacter(id);
  }

  function openInPoseEditor(modelId: number) {
    onclose(null);
    openPoseEditorWithModel(modelId);
  }

  let form = $state<HTMLFormElement | undefined>();

  /** Ctrl+Enter keeps it from any field, and Enter from a line field; the Enter of an IME
   * that composes (told by either sign a browser gives) keeps nothing. */
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Enter") {
      return;
    }
    const line =
      event.target instanceof HTMLElement && event.target.tagName === "INPUT";
    if (event.isComposing || event.keyCode === 229) {
      if (line) {
        event.preventDefault();
      }
      return;
    }
    if (event.ctrlKey || event.metaKey || line) {
      event.preventDefault();
      form?.requestSubmit();
    }
  }

  /** Puts the keys on picture `id`, else, with none left, on the button that adds pictures. */
  async function focusPicture(id: number | undefined) {
    await tick();
    (
      (id === undefined
        ? null
        : list?.querySelector<HTMLElement>(
            `[data-picture="${id}"] [data-thumb]`,
          )) ?? document.querySelector<HTMLElement>("[data-pick]")
    )?.focus();
  }

  /** Moves the picture at `index` one before or after; the keys go with it. */
  function move(index: number, step: -1 | 1) {
    const id = bundle[index].id;
    bundle = moved(
      bundle.map((_, at) => at),
      index,
      step,
    ).map((at) => bundle[at]);
    void focusPicture(id);
  }

  /** Takes the picture at `index` off; the keys go on to the one in its place. */
  function remove(index: number) {
    bundle = taken(
      bundle.map((_, at) => at),
      index,
    ).map((at) => bundle[at]);
    void focusPicture(bundle[Math.min(index, bundle.length - 1)]?.id);
  }

  /** The keys of the picture they are on: one stop for each, its buttons left to the mouse. */
  function onpicturekey(event: KeyboardEvent, index: number) {
    const act = arranging(event);
    if (act === null) {
      return;
    }
    event.preventDefault();
    if (act === "remove") {
      remove(index);
    } else {
      move(index, act === "earlier" ? -1 : 1);
    }
  }

  async function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) {
      return;
    }
    errors = {};
    failed = null;
    if (name.trim() === "") {
      errors = { name: "名前を書いてください" };
      document.getElementById("character-name")?.focus();
      return;
    }
    saving = true;
    const asked = {
      name: name.trim(),
      memo: memo.trim(),
      tags: kept(tags),
      description: description.trim(),
      pictures: bundle.map(({ id, role }) => ({ id, role: role.trim() })),
    };
    try {
      const saved =
        start.character === null
          ? await createCharacter({
              ...asked,
              ...(reading.trim() === "" ? {} : { reading: reading.trim() }),
            })
          : await changeCharacter(start.character.id, {
              ...asked,
              reading: reading.trim(),
            });
      onclose(saved);
    } catch (error) {
      if (
        error instanceof Refused &&
        error.status === 409 &&
        error.message.startsWith("name")
      ) {
        errors = {
          name: "同じ名前のキャラクターがあります（大文字と小文字、空白と _ は区別しません）",
        };
        document.getElementById("character-name")?.focus();
      } else if (
        error instanceof Refused &&
        error.status === 400 &&
        error.message.startsWith("reading")
      ) {
        errors = { reading: "読みはかなで書いてください" };
        document.getElementById("character-reading")?.focus();
      } else {
        failed = error instanceof Error ? error.message : String(error);
      }
    } finally {
      saving = false;
    }
  }
</script>

<Modal
  title={start.character === null
    ? "新しいキャラクター"
    : "キャラクターを変える"}
  size="wide"
  onclose={() => onclose(null)}
>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form
    class="character-editor"
    id="character-editor"
    {onsubmit}
    {onkeydown}
    novalidate
    bind:this={form}
  >
    <div class="names">
      <div class="field">
        <label class="label" for="character-name">名前</label>
        <input
          id="character-name"
          type="text"
          autocomplete="off"
          data-autofocus
          bind:value={name}
          aria-invalid={errors.name === undefined ? undefined : "true"}
          aria-describedby={errors.name === undefined
            ? undefined
            : "character-name-error"}
        />
        {#if errors.name !== undefined}
          <p class="error" id="character-name-error">{errors.name}</p>
        {/if}
      </div>
      <div class="field">
        <label class="label" for="character-reading">読み（かな・任意）</label>
        <input
          id="character-reading"
          type="text"
          autocomplete="off"
          bind:value={reading}
          aria-invalid={errors.reading === undefined ? undefined : "true"}
          aria-describedby={errors.reading === undefined
            ? undefined
            : "character-reading-error"}
        />
        {#if errors.reading !== undefined}
          <p class="error" id="character-reading-error">{errors.reading}</p>
        {/if}
      </div>
    </div>

    <fieldset class="bundle">
      <div class="head">
        <legend class="label">
          束の絵<span class="count">{bundle.length}枚</span>
        </legend>
        <button
          class="btn compact"
          type="button"
          data-pick
          onclick={() => (picking = true)}
        >
          棚から選ぶ
        </button>
      </div>
      {#if bundle.length === 0}
        <p class="muted">
          絵はまだありません。棚から選ぶか、棚の一覧で選んだ絵を足せます
        </p>
      {:else}
        <p class="muted">先頭から順に使います</p>
        <ol class="rows" bind:this={list}>
          {#each bundle as picture, index (picture.id)}
            {@const n = index + 1}
            <li data-picture={picture.id}>
              <span class="number" aria-hidden="true">{n}</span>
              <!-- one stop for each picture: its keys move it and take it off -->
              <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
              <img
                class="checker"
                src={finalSmall(picture.id)}
                alt="{n}枚目の絵"
                loading="lazy"
                tabindex="0"
                data-thumb
                aria-keyshortcuts="Shift+ArrowUp Shift+ArrowDown Delete"
                onkeydown={(event) => onpicturekey(event, index)}
              />
              <input
                type="text"
                autocomplete="off"
                data-role
                aria-label="{n}枚目の役割"
                placeholder="役割（正面・全身・表情など）"
                bind:value={picture.role}
              />
              <span class="actions">
                <button
                  class="icon-btn"
                  type="button"
                  tabindex="-1"
                  aria-label="{n}枚目を前へ"
                  title="前へ"
                  disabled={index === 0}
                  onclick={() => move(index, -1)}
                >
                  <Icon name="chevron-up" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  tabindex="-1"
                  aria-label="{n}枚目を後へ"
                  title="後へ"
                  disabled={index === bundle.length - 1}
                  onclick={() => move(index, 1)}
                >
                  <Icon name="chevron-down" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  tabindex="-1"
                  aria-label="{n}枚目を外す"
                  title="外す"
                  onclick={() => remove(index)}
                >
                  <Icon name="x" />
                </button>
              </span>
            </li>
          {/each}
        </ol>
      {/if}
    </fieldset>

    <PromptField
      id="character-tags"
      label="外見のタグ"
      rows={3}
      bind:value={tags}
      model={models.chosen}
    />
    <PromptField
      id="character-description"
      label="描写"
      rows={3}
      bind:value={description}
      model={edit.model?.id ?? null}
    />
    <div class="field">
      <label class="label" for="character-memo">メモ</label>
      <textarea id="character-memo" rows="2" bind:value={memo}></textarea>
    </div>

    {#if start.character !== null}
      <fieldset class="bundle">
        <div class="head">
          <legend class="label">
            紐づく 3D モデル<span class="count">{linkedModels.length}件</span>
          </legend>
          <button
            class="btn compact"
            type="button"
            data-open-models3d
            onclick={openInModels3d}
          >
            3D モデル管理で開く
          </button>
        </div>
        {#if modelsLoading}
          <p class="muted">読み込み中…</p>
        {:else if linkedModels.length === 0}
          <p class="muted">紐づく 3D モデルはまだありません</p>
        {:else}
          <ul class="rows linked-models">
            {#each linkedModels as model (model.id)}
              <li data-linked-model3d={model.id}>
                <div class="model-meta">
                  <span class="model-name">{model.name}</span>
                  <span class="muted">
                    {modelStateLabel(model.state)} ・ {model.format.toUpperCase()}
                    ・ {model.rigged ? "リグ済み" : "未リグ"}
                  </span>
                </div>
                {#if model.state === "ready" && model.rigged}
                  <button
                    class="btn compact"
                    type="button"
                    data-open-model-pose
                    onclick={() => openInPoseEditor(model.id)}
                  >
                    ポーズエディタ
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </fieldset>
    {/if}
  </form>

  <!-- what keeps it or calls it off: below what scrolls, seen in a low window as well -->
  {#snippet footer()}
    {#if failed !== null}
      <p class="error failed" role="alert">保存できませんでした: {failed}</p>
    {/if}
    <button class="btn" type="button" onclick={() => onclose(null)}>
      キャンセル
    </button>
    <button
      class="btn primary"
      type="submit"
      form="character-editor"
      aria-busy={saving}
    >
      {#if saving}<span class="spinner" aria-hidden="true"></span>{/if}保存
    </button>
  {/snippet}
</Modal>

{#if picking}
  <ShelfPicker
    lead="選んだ順に束の後ろへ足します（{bundle.length}枚）"
    chosen={bundle.map((picture) => picture.id)}
    onpick={(id) => (bundle = appended(bundle, [id]).pictures)}
    onclose={() => {
      picking = false;
      void tick().then(() =>
        document.querySelector<HTMLElement>("[data-pick]")?.focus(),
      );
    }}
  />
{/if}

<style lang="sass">
  .character-editor
    display: flex
    flex-direction: column
    gap: var(--sp-4)

  // the name and its reading side by side where they fit
  .names
    display: grid
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr))
    gap: var(--sp-3)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  input, textarea
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

    &:focus-visible
      border-color: var(--c-accent)

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  textarea
    resize: vertical

  .bundle
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0
    margin: 0
    padding: 0
    border: none

  .head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  legend
    float: left
    padding: 0

  .count
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .muted
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  // each picture in the order it is used, its number, its role and its ways
  .rows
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
      padding: var(--sp-2) 0
      border-bottom: 1px solid var(--c-border)

    img
      flex-shrink: 0
      width: 56px
      height: 56px
      object-fit: cover
      border-radius: var(--radius-sm)
      cursor: default

    input
      flex: 1
      min-width: 0

  .number
    flex-shrink: 0
    min-width: 20px
    color: var(--c-muted)
    font-size: var(--fs-sm)
    text-align: right

  .actions
    display: flex
    flex-shrink: 0

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  // why it was not kept, over the whole of the foot of the dialog
  .failed
    flex-basis: 100%
    margin: 0

  .linked-models li
    justify-content: space-between

  .model-meta
    display: flex
    flex-direction: column
    gap: 2px
    min-width: 0

  .model-name
    font-weight: 500
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap
</style>
