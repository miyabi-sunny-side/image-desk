<script lang="ts">
  // The edit: a model that edits pictures, the pictures of the shelf it is made from in the
  // order its instruction counts them, the instruction, how many and the seed. Its prompt field
  // is the prompt of the page, with the candidates, the words by their categories, the sets,
  // the history and the text sent (DESIGN.md, 加工の画面).
  import { tick, untrack } from "svelte";

  import { finalSmall } from "./api";
  import CharacterChooser from "./CharacterChooser.svelte";
  import { converting } from "./convert.svelte";
  import DeskTabs from "./DeskTabs.svelte";
  import { edit, EDIT_MOST } from "./edit.svelte";
  import { write } from "./editing";
  import { bundled, fitting, pictureTag } from "./edits";
  import { fields, type FieldId } from "./fields.svelte";
  import Icon from "./Icon.svelte";
  import { familyLabel, loadModels } from "./models.svelte";
  import PromptField from "./PromptField.svelte";
  import PromptTools from "./PromptTools.svelte";
  import SentPreview from "./SentPreview.svelte";
  import ShelfPicker from "./ShelfPicker.svelte";

  let { oninpaint }: { oninpaint?: (id: number) => void } = $props();

  let picking = $state(false);
  let choosing = $state(false);

  // the models are read when the page opens on the edits, as the gachas read them
  $effect(() => {
    void loadModels();
  });

  // what is filled in is kept for the next visit
  $effect(() => {
    JSON.stringify(edit.draft);
    untrack(() => edit.keep());
  });

  const model = $derived(edit.model);
  const usable = $derived(edit.models.filter((one) => one.available));

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    void edit.submit();
  }

  /** The characters closed: the keys go back to the button that opened them, else, the model
   * taking no more, on to the instruction. */
  async function chosen() {
    choosing = false;
    await tick();
    const opener = document.querySelector<HTMLButtonElement>(
      "[data-from-character]",
    );
    if (opener !== null && !opener.disabled) {
      opener.focus();
    } else {
      fields.element("positive")?.focus();
    }
  }

  /** Writes the name of picture `n` into the instruction at its caret. */
  function name(n: number) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    write(field, pictureTag(field.value, field.selectionStart, n));
  }
</script>

{#snippet tools(id: FieldId)}
  <PromptTools {id} />
{/snippet}

<form class="edit-form" {onsubmit} novalidate aria-label="加工">
  <DeskTabs />
  <div class="field">
    <label class="label hidden" for="edit-model">加工のモデル</label>
    <select
      id="edit-model"
      value={model?.id ?? ""}
      disabled={usable.length === 0}
      onchange={(event) => edit.choose(event.currentTarget.value)}
    >
      {#if model === null}
        <option value="" disabled>使えるモデルがありません</option>
      {/if}
      {#each edit.models as one (one.id)}
        <option value={one.id} disabled={!one.available}>
          {one.name}（{familyLabel(
            one.family,
          )}・{one.pictures}枚まで）{one.available ? "" : "（未導入）"}
        </option>
      {/each}
    </select>
    {#if usable.length === 0}
      <p class="muted" role="status">
        加工の系統のモデルがまだ使えません。H3-ImageやP-Image-OSSなどの加工のモデルを入れると、ここで絵を加工できます。
      </p>
    {/if}
  </div>

  <fieldset class="inputs" disabled={model === null}>
    <div class="head">
      <legend class="label">
        入力の絵<span class="count"
          >{edit.draft.inputs.length}/{edit.limit}</span
        >
      </legend>
      <span class="head-actions">
        {#if oninpaint !== undefined}
          <button
            class="btn small"
            type="button"
            disabled={edit.draft.inputs.length === 0}
            title="1枚目の絵の一部を描き直す"
            onclick={() => oninpaint?.(edit.draft.inputs[0])}
          >
            一部を描き直す
          </button>
        {/if}
        <button
          class="btn small"
          type="button"
          disabled={edit.draft.inputs.length >= edit.limit}
          onclick={() => (picking = true)}
        >
          棚から選ぶ
        </button>
        <button
          class="btn small"
          type="button"
          data-from-character
          disabled={edit.draft.inputs.length >= edit.limit}
          onclick={() => (choosing = true)}
        >
          キャラクターから入れる
        </button>
      </span>
    </div>
    {#if edit.draft.inputs.length === 0}
      <p class="muted">
        絵なしなら指示の文だけから描きます。棚の絵は、拡大表示の「加工へ渡す」か、升でaを押しても足せます。
      </p>
    {:else}
      <ol class="chips">
        {#each edit.draft.inputs as input, index (input)}
          {@const n = index + 1}
          <li data-input={input}>
            <span class="picture">
              <span class="number">{n}</span>
              <img src={finalSmall(input)} alt="入力 {n}" loading="lazy" />
            </span>
            <span class="actions">
              <button
                class="icon-btn"
                type="button"
                aria-label="{n}枚目を前へ"
                title="前へ"
                disabled={index === 0}
                onclick={() => edit.move(index, -1)}
              >
                <Icon name="chevron-left" />
              </button>
              <button
                class="icon-btn"
                type="button"
                aria-label="{n}枚目を後へ"
                title="後へ"
                disabled={index === edit.draft.inputs.length - 1}
                onclick={() => edit.move(index, 1)}
              >
                <Icon name="chevron-right" />
              </button>
              <button
                class="tag"
                type="button"
                aria-label="指示に{n}枚目の札を入れる"
                title="指示に札を入れる"
                onclick={() => name(n)}>札</button
              >
              <button
                class="icon-btn"
                type="button"
                aria-label="{n}枚目を外す"
                title="外す"
                onclick={() => edit.remove(index)}
              >
                <Icon name="x" />
              </button>
            </span>
          </li>
        {/each}
      </ol>
    {/if}
    {#if edit.note !== null}
      <p class="note" role="status">{edit.note}</p>
    {/if}
    {#if edit.errors.inputs !== undefined}
      <p class="error">{edit.errors.inputs}</p>
    {/if}
  </fieldset>

  <PromptField
    id="positive"
    label="指示"
    rows={4}
    bind:value={edit.draft.prompt}
    error={edit.errors.prompt}
    note={converting.failure ?? undefined}
    aside={tools}
    model={model?.id ?? null}
  />
  <SentPreview
    model={model?.id ?? null}
    positive={edit.draft.prompt}
    negative=""
  />

  <div class="more">
    <div class="field">
      <label class="label" for="edit-count">枚数</label>
      <input
        id="edit-count"
        type="number"
        inputmode="numeric"
        min="1"
        max={EDIT_MOST}
        bind:value={edit.draft.count}
        aria-invalid={edit.errors.count === undefined ? undefined : "true"}
      />
      {#if edit.errors.count !== undefined}
        <p class="error">{edit.errors.count}</p>
      {/if}
    </div>
    <div class="field">
      <label class="label" for="edit-seed">seed</label>
      <input
        id="edit-seed"
        type="number"
        inputmode="numeric"
        placeholder="自動"
        bind:value={edit.draft.seed}
      />
    </div>
  </div>

  <button
    class="btn primary"
    type="submit"
    disabled={model === null}
    aria-busy={edit.sending}
  >
    {#if edit.sending}<span class="spinner" aria-hidden="true"
      ></span>{/if}加工する
  </button>
  {#if edit.refused !== null}
    <p class="error" role="alert">頼めませんでした: {edit.refused}</p>
  {/if}
</form>

{#if picking}
  <ShelfPicker
    lead="選んだ順に入力の後ろへ足します（{edit.draft.inputs
      .length}/{edit.limit}枚）"
    chosen={edit.draft.inputs}
    note={edit.note}
    onpick={(id) => edit.add(id)}
    onclose={() => (picking = false)}
  />
{/if}

{#if choosing}
  <CharacterChooser
    title="キャラクターから入れる"
    lead="束の絵を先頭から入力の後ろへ入れます（{edit.draft.inputs
      .length}/{edit.limit}枚）"
    tell={(character) =>
      fitting(
        character.pictures.length,
        bundled(
          edit.draft.inputs,
          character.pictures.map((picture) => picture.id),
          edit.limit,
        ),
      )}
    onchoose={(character) => {
      edit.bring(
        character.name,
        character.pictures.map((picture) => picture.id),
      );
      void chosen();
    }}
    onclose={() => void chosen()}
  />
{/if}

<style lang="sass">
  .edit-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.2

  select, input
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit

    &:disabled
      opacity: 0.5

  input[aria-invalid="true"]
    border-color: var(--c-danger)

  // the tabs of the desks stand where the label stood: the name stays for what reads it
  .hidden
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap

  .muted
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .inputs
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0
    margin: 0
    padding: 0
    border: none

  .head
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  legend
    float: left
    padding: 0

  .head-actions
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .count
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

  .small
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    padding: var(--sp-1) var(--sp-2)
    font-size: var(--fs-sm)

    :global(.icon)
      width: 16px
      height: 16px

  // each picture with the number the instruction names it by, and what is done to it
  .chips
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

    li
      display: flex
      flex-direction: column
      gap: 2px
      padding: var(--sp-1)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)

  .picture
    position: relative

    img
      display: block
      width: 112px
      height: 72px
      object-fit: cover
      border-radius: var(--radius-sm)
      background: var(--c-wash-base)

  .number
    position: absolute
    top: 2px
    left: 2px
    min-width: 20px
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600
    text-align: center

  .actions
    display: flex
    justify-content: space-between

    .icon-btn
      width: 28px
      height: 28px

      :global(.icon)
        width: 16px
        height: 16px

    .icon-btn:disabled
      opacity: 0.4
      cursor: default

  .tag
    min-width: 28px
    height: 28px
    padding: 0 var(--sp-1)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-xs)
    cursor: pointer

  .note
    margin: 0
    color: var(--c-on-surface)
    font-size: var(--fs-sm)

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .more
    display: flex
    gap: var(--sp-2)

    .field
      flex: 1
      min-width: 0

  .primary
    min-height: 44px
</style>
