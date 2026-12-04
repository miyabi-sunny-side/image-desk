<script lang="ts">
  // The edit: a model that edits pictures, the pictures of the shelf it is made from in the
  // order its instruction counts them, the instruction, how many and the seed. Its prompt field
  // is the prompt of the page, with the candidates, the words by their categories, the sets,
  // the history and the text sent (DESIGN.md, 加工の画面).
  import { tick, untrack } from "svelte";

  import { finalSmall } from "./api";
  import CharacterChooser from "./CharacterChooser.svelte";
  import { converting } from "./convert.svelte";
  import { scrollCues } from "./cues";
  import DeskTabs from "./DeskTabs.svelte";
  import { edit, EDIT_MOST } from "./edit.svelte";
  import { write } from "./editing";
  import { bundled, fitting, pictureTag } from "./edits";
  import { fields, type FieldId } from "./fields.svelte";
  import Icon from "./Icon.svelte";
  import { arranging } from "./keys";
  import { familyLabel, loadModels } from "./models.svelte";
  import PromptField from "./PromptField.svelte";
  import PromptTools from "./PromptTools.svelte";
  import SentPreview from "./SentPreview.svelte";
  import ShelfPicker from "./ShelfPicker.svelte";
  import TemplateEditor from "./TemplateEditor.svelte";
  import { fromEdit } from "./templating";

  let { oninpaint }: { oninpaint?: (id: number) => void } = $props();

  let picking = $state(false);
  let choosing = $state(false);
  /** Whether the edit is being kept as a template. */
  let keeping = $state(false);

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

  /** Why the edit cannot be asked for yet, told by the button that asks: pictures it may do
   * without, an instruction it may not. */
  const why = $derived(
    model === null
      ? null
      : edit.draft.prompt.trim() === ""
        ? "指示を書くと加工できます"
        : null,
  );

  /** A dialog that `selector` opened closed: the keys go back to that button, else, it being
   * of no use now (the model takes no more), on to the instruction. */
  async function backTo(selector: string) {
    await tick();
    const opener = document.querySelector<HTMLButtonElement>(selector);
    if (opener !== null && !opener.disabled) {
      opener.focus();
    } else {
      fields.element("positive")?.focus();
    }
  }

  async function chosen() {
    choosing = false;
    await backTo("[data-from-character]");
  }

  /** Puts the keys on the picture at `index` of the pictures, else on the button that picks
   * pictures from the shelf. */
  async function focusInput(index: number) {
    await tick();
    const pictures = document.querySelectorAll<HTMLElement>(
      ".edit-form [data-input] [data-picture]",
    );
    (
      pictures[Math.min(index, pictures.length - 1)] ??
      document.querySelector<HTMLElement>("[data-pick]")
    )?.focus();
  }

  function move(index: number, step: -1 | 1) {
    edit.move(index, step);
    const to = index + step;
    void focusInput(to < 0 || to >= edit.draft.inputs.length ? index : to);
  }

  function remove(index: number) {
    edit.remove(index);
    void focusInput(index);
  }

  /** The keys of the picture they are on, one stop for each: Shift and an arrow move it,
   * Delete takes it off, Enter writes its name into the instruction. */
  function onpicturekey(event: KeyboardEvent, index: number) {
    if (event.key === "Enter" && !event.isComposing && !event.repeat) {
      event.preventDefault();
      name(index + 1);
      return;
    }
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
  <!-- what is filled in: in a wide window it ends above what sends it, and scrolls within -->
  <div class="fill" data-fill use:scrollCues>
    <div class="cue top" aria-hidden="true"></div>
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
      {#if usable.length > 1}
        <details class="also" open={(edit.draft.also ?? []).length > 0}>
          <summary
            >ほかのモデルにも頼む{edit.others.length > 0
              ? `（${edit.others.length}）`
              : ""}</summary
          >
          <div class="also-list">
            {#each usable.filter((one) => one.id !== model?.id) as one (one.id)}
              <label
                ><input
                  type="checkbox"
                  checked={(edit.draft.also ?? []).includes(one.id)}
                  onchange={() => edit.toggleAlso(one.id)}
                />{one.name}（{one.pictures}枚まで）</label
              >
            {/each}
          </div>
        </details>
      {/if}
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
              data-inpaint-first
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
            data-pick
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
              <!-- one stop for each picture: its keys do what its buttons do -->
              <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
              <span
                class="picture"
                tabindex="0"
                role="img"
                aria-label="{n}枚目の絵"
                aria-keyshortcuts="Shift+ArrowLeft Shift+ArrowRight Delete Enter"
                title="Shift+←→で並べ替え、Deleteで外す、Enterで指示に札を入れる"
                data-picture
                onkeydown={(event) => onpicturekey(event, index)}
              >
                <span class="number" aria-hidden="true">{n}</span>
                <img
                  class="checker"
                  src={finalSmall(input)}
                  alt=""
                  loading="lazy"
                />
              </span>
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
                  <Icon name="chevron-left" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  tabindex="-1"
                  aria-label="{n}枚目を後へ"
                  title="後へ"
                  disabled={index === edit.draft.inputs.length - 1}
                  onclick={() => move(index, 1)}
                >
                  <Icon name="chevron-right" />
                </button>
                <button
                  class="tag"
                  type="button"
                  tabindex="-1"
                  aria-label="指示に{n}枚目の札を入れる"
                  title="指示に札を入れる"
                  onclick={() => name(n)}>札</button
                >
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
      <!-- the edit as it is, kept under a name, to be applied to other pictures -->
      <button
        class="btn small keep"
        type="button"
        data-keep-template
        disabled={model === null}
        onclick={() => (keeping = true)}>型として保存</button
      >
    </div>
    <div class="cue bottom" aria-hidden="true"></div>
  </div>

  <!-- what sends it, below what is filled in and never over it -->
  <div class="send">
    <button
      class="btn primary"
      type="submit"
      disabled={model === null || why !== null}
      aria-busy={edit.sending}
      aria-describedby={why === null ? undefined : "edit-why"}
    >
      {#if edit.sending}<span class="spinner" aria-hidden="true"
        ></span>{/if}加工する{edit.others.length > 0
        ? `（${edit.others.length + 1}モデル）`
        : ""}
    </button>
    {#if why !== null}
      <p class="muted" id="edit-why" role="status">{why}</p>
    {/if}

    {#if edit.refused !== null}
      <p class="error" role="alert">頼めませんでした: {edit.refused}</p>
    {/if}
  </div>
</form>

{#if picking}
  <ShelfPicker
    lead="選んだ順に入力の後ろへ足します（{edit.draft.inputs
      .length}/{edit.limit}枚）"
    chosen={edit.draft.inputs}
    note={edit.note}
    onpick={(id) => edit.add(id)}
    onclose={() => {
      picking = false;
      void backTo("[data-pick]");
    }}
  />
{/if}

{#if keeping}
  <TemplateEditor
    start={fromEdit({ ...edit.draft, model: model?.id ?? null })}
    onclose={() => {
      keeping = false;
      void backTo("[data-keep-template]");
    }}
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
    border-radius: var(--radius-sm)

    img
      display: block
      width: 112px
      height: 72px
      object-fit: cover
      border-radius: var(--radius-sm)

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

  // the other models the edit is asked of: folded, a line of the model's field
  .fill, .send
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  // the cues at the ends of what is filled in take no place among the fields
  .fill > :global(.cue.top)
    margin-bottom: calc(var(--sp-3) * -1)

  .fill > :global(.cue.bottom)
    margin-top: calc(var(--sp-3) * -1)

  // a wide window holds the form within it, below the header, however much is filled in (more
  // models asked of, more pictures in): what is filled in scrolls within itself and ends
  // above what sends it, which takes its own place below it, so that nothing lies under it
  @media (min-width: 1024px)
    // as the button that sent it once stood: 8px above the window's foot, 8px apart from what
    // is filled in and from the tabs, so that one picture in and nothing open is seen whole
    .edit-form
      gap: var(--sp-2)
      max-height: calc(100dvh - var(--header-h) - var(--sp-5) - var(--sp-2))

    .fill
      flex: 0 1 auto
      min-height: 0
      overflow-y: auto
      // the ring of the keys is not cut at its sides
      margin: calc(var(--sp-1) * -1)
      padding: var(--sp-1)

    .send
      flex: none

  .also
    font-size: var(--fs-sm)

    summary
      color: var(--c-muted)
      cursor: pointer

  .also-list
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    padding-top: var(--sp-1)

    label
      display: inline-flex
      align-items: center
      gap: var(--sp-1)
      min-height: 32px

    input
      min-height: 0
      padding: 0

  .keep
    flex-shrink: 0
    align-self: flex-end
    min-height: 44px

  .more
    display: flex
    gap: var(--sp-2)

    .field
      flex: 1
      min-width: 0

</style>
