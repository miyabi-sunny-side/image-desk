<script lang="ts">
  // The shelf at a path of its own: every finished picture, the newest first, of one kind when
  // asked, read on as far as wanted; the keys move among them as among the cells of the gachas.
  // Some of them are chosen, in order, to do one thing with them all.
  import { tick } from "svelte";

  import { finalSmall, type FinalKind, type ToolWork } from "./api";
  import { bundling } from "./bundling.svelte";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import ImportButton from "./ImportButton.svelte";
  import { imports } from "./imports.svelte";
  import { loadModels } from "./models.svelte";
  import { selection } from "./selection.svelte";
  import ActionMenu, { type Choice } from "./ActionMenu.svelte";
  import { album } from "./album.svelte";
  import { labeling } from "./labeling.svelte";
  import HoldNotice from "./HoldNotice.svelte";
  import { models } from "./models.svelte";
  import { toolFor, unusable, WORKS } from "./tools";
  import { working } from "./working.svelte";
  import { applying } from "./applying.svelte";
  import { kindOf, KIND_NAMES, markOf } from "./shelf";
  import { stateName } from "./words";

  let { onopen }: { onopen: (id: number) => void } = $props();

  // what was chosen is let go of once the shelf is left
  $effect(() => () => selection.stop());

  /** A press on a picture opens it, or while choosing, chooses it (only one drawn). */
  function press(id: number, drawn: boolean) {
    if (!selection.on) {
      onopen(id);
    } else if (drawn) {
      selection.toggle(id);
    }
  }

  /** What else is done with the pictures chosen: a tool on each, a template or a flow, or a
   * character made of them or added to. Nothing is done with none chosen. */
  const others = $derived.by((): Choice[] => {
    const none = selection.ids.length === 0 ? "絵を選んでください" : null;
    const work = (does: ToolWork): Choice => ({
      label: WORKS[does].ask,
      mark: `data-${does}`,
      run: () => void toolOn(does),
      why:
        none ??
        (working.sending
          ? "頼んでいます…"
          : unusable(toolFor(models.tools, does))),
    });
    return [
      ...(models.tools.length === 0 ? [] : [work("upscale"), work("cutout")]),
      {
        label: "型・流れを当てる…",
        mark: "data-apply",
        run: () => applying.open([...selection.ids], "shelf"),
        why: none,
      },
      {
        label: "キャラクターにする",
        mark: "data-create",
        run: () => bundling.create(selection.ids, "shelf"),
        why: none,
        apart: true,
      },
      {
        label: "キャラクターへ足す",
        mark: "data-add",
        run: () => bundling.add(selection.ids, "shelf"),
        why: none,
      },
    ];
  });

  /** Puts the pictures chosen in the album; the choosing is over. */
  async function toAlbum() {
    const ids = [...selection.ids];
    await album.add(ids);
    if (album.failed === null) {
      told = `${ids.length}枚をアルバムに入れました`;
      selection.stop();
      await tick();
      document
        .querySelector<HTMLElement>('.shelf-screen [data-cell][tabindex="0"]')
        ?.focus();
    }
  }

  /** What was done last with the pictures chosen, besides what tells of itself. */
  let told = $state<string | null>(null);

  /** Has the tool that does `does` work on each picture chosen; once all are asked for, the
   * choosing is over. */
  async function toolOn(does: ToolWork) {
    await working.ask(does, [...selection.ids], "shelf");
    if (working.told?.failed === false) {
      selection.stop();
      await tick();
      document
        .querySelector<HTMLElement>('.shelf-screen [data-cell][tabindex="0"]')
        ?.focus();
    }
  }

  /** Stops choosing; the keys go back to the picture they act on. */
  function stopChoosing() {
    selection.stop();
    void tick().then(() =>
      document
        .querySelector<HTMLElement>('.shelf-screen [data-cell][tabindex="0"]')
        ?.focus(),
    );
  }

  let title = $state<HTMLElement | undefined>();
  let reading = $state(false);
  let failed = $state<string | null>(null);

  $effect(() => {
    title?.focus({ preventScroll: true });
  });

  // the names of the models the viewer tells, also when the page opens here
  $effect(() => {
    void loadModels();
  });

  const current = $derived(
    feed.finals.some((final) => final.id === feed.currentFinal)
      ? feed.currentFinal
      : (feed.finals[0]?.id ?? null),
  );

  async function more() {
    reading = true;
    failed = null;
    const from = feed.finals.length;
    try {
      await feed.moreOfFinals();
      await tick();
      document
        .querySelector<HTMLElement>(
          `.shelf-screen [data-cell][data-id="${feed.finals[from]?.id}"]`,
        )
        ?.focus();
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    } finally {
      reading = false;
    }
  }
</script>

<div class="shelf-screen" data-screen="shelf">
  <div class="head">
    <h1 tabindex="-1" bind:this={title}>棚</h1>
    <select
      class="kind"
      aria-label="棚の絵の種類"
      value={feed.finalKind ?? ""}
      onchange={(event) =>
        void feed.showKind(
          event.currentTarget.value === ""
            ? null
            : (event.currentTarget.value as FinalKind),
        )}
    >
      <option value="">すべて</option>
      {#each Object.entries(KIND_NAMES) as [kind, label] (kind)}
        <option value={kind}>{label}</option>
      {/each}
    </select>
    <ImportButton />
    <button
      class="btn small"
      type="button"
      aria-pressed={selection.on}
      data-choose
      onclick={() => (selection.on ? stopChoosing() : selection.start())}
    >
      選ぶ
    </button>
  </div>
  <HoldNotice />
  {#each imports.failures as why (why)}
    <p class="error" role="alert">取り込めませんでした: {why}</p>
  {/each}
  {#if told !== null}
    <p class="told" role="status">{told}</p>
  {/if}
  {#if album.failed !== null}
    <p class="error" role="alert">できませんでした: {album.failed}</p>
  {/if}
  {#if applying.told?.from === "shelf"}
    <p
      class={applying.told.failed ? "error" : "told"}
      role={applying.told.failed ? "alert" : "status"}
    >
      {applying.told.text}
    </p>
  {/if}
  {#if working.told?.from === "shelf"}
    <p
      class={working.told.failed ? "error" : "told"}
      role={working.told.failed ? "alert" : "status"}
    >
      {working.told.text}
    </p>
  {/if}
  {#if bundling.told?.from === "shelf"}
    <p
      class={bundling.told.failed ? "error" : "told"}
      role={bundling.told.failed ? "alert" : "status"}
    >
      {bundling.told.text}
    </p>
  {/if}
  {#if feed.state === "ready" && feed.finals.length === 0}
    <p class="muted">
      {feed.finalKind === null
        ? "棚はまだ空です"
        : `${KIND_NAMES[feed.finalKind]}の絵はまだありません`}
    </p>
  {:else}
    <ul class="cells grid" data-region="finals">
      {#each feed.finals as final (final.id)}
        {@const at = selection.ids.indexOf(final.id)}
        <li>
          <button
            class="cell"
            type="button"
            data-cell
            data-id={final.id}
            data-state={final.state}
            data-kind={kindOf(final)}
            data-album={final.album === true ? "" : undefined}
            tabindex={final.id === current ? 0 : -1}
            aria-pressed={selection.on ? at >= 0 : undefined}
            aria-label="{markOf(final, models.list)} {final.id} {stateName(
              final.state,
            )}{final.album === true ? '（アルバム）' : ''}{at >= 0
              ? `（${at + 1}番目に選択）`
              : ''}"
            onclick={() => press(final.id, final.state === "done")}
            onfocus={() => (feed.currentFinal = final.id)}
          >
            {#if final.state === "done"}
              <img
                class="checker"
                src={finalSmall(final.id)}
                alt=""
                loading="lazy"
              />
            {:else if final.state === "running"}
              <span class="spinner" aria-hidden="true"></span>
            {:else if final.state === "waiting"}
              <span class="note" aria-hidden="true"><Icon name="clock" /></span>
            {:else if final.state === "failed"}
              <span class="note" aria-hidden="true"
                ><Icon name="triangle-alert" /></span
              >
            {/if}
            {#if kindOf(final) !== "gacha"}
              <span class="mark" aria-hidden="true"
                >{markOf(final, models.list)}</span
              >
            {/if}
            {#if final.album === true}
              <span class="kept" aria-hidden="true"
                ><Icon name="star-filled" /></span
              >
            {/if}
            {#if at >= 0}
              <span class="order" aria-hidden="true">{at + 1}</span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
    {#if reading}
      <p class="muted" role="status">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if feed.moreFinals}
      <button class="btn more" type="button" onclick={() => void more()}
        >続きを読み込む</button
      >
    {:else if feed.finals.length > 0}
      <p class="muted">ここまで（{feed.finals.length}枚）</p>
    {/if}
    {#if failed !== null}
      <p class="error" role="alert">読み込めませんでした: {failed}</p>
    {/if}
  {/if}
  {#if selection.on}
    <div class="chosen" role="group" aria-label="選んだ絵">
      <span class="count" role="status">{selection.ids.length}枚を選択</span>
      <!-- the album and its labels at hand; the rest under 使う -->
      <button
        class="btn"
        type="button"
        data-to-album
        disabled={selection.ids.length === 0}
        onclick={() => void toAlbum()}
      >
        アルバムへ
      </button>
      <button
        class="btn"
        type="button"
        data-label
        disabled={selection.ids.length === 0}
        onclick={() => labeling.open(selection.ids)}
      >
        ラベル…
      </button>
      <ActionMenu label="使う" id="chosen-choices" choices={others} />
      <button
        class="icon-btn"
        type="button"
        aria-label="選ぶのをやめる"
        title="選ぶのをやめる"
        onclick={stopChoosing}
      >
        <Icon name="x" />
      </button>
    </div>
  {/if}
</div>

<style lang="sass">
  .shelf-screen
    display: flex
    flex-direction: column
    gap: var(--sp-4)
    width: 100%
    max-width: 1600px
    margin: 0 auto

  .head
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  h1
    margin: 0 var(--sp-2) 0 0
    font-size: var(--fs-xl)
    font-weight: 600

    &:focus
      outline: none

  .kind
    min-height: 32px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)

  p
    margin: 0

  .muted
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)

  // squares of 128px, each picture whole in its square, as many to a row as fit
  .grid
    display: grid
    grid-template-columns: repeat(auto-fill, 128px)
    gap: var(--sp-2)

  .cell
    width: 128px
    height: 128px

    // the picture whole in its square, the check behind it alone (not around it)
    img
      width: auto
      height: auto
      max-width: 100%
      max-height: 100%

  .mark
    position: absolute
    left: 4px
    bottom: 4px
    max-width: calc(100% - 8px)
    overflow: hidden
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600
    text-overflow: ellipsis
    white-space: nowrap

  .more
    align-self: flex-start

  // as small as the button that brings pictures beside it
  .small
    padding: var(--sp-1) var(--sp-2)
    font-size: var(--fs-sm)

  .btn[aria-pressed="true"]
    border-color: var(--c-accent)
    background: var(--c-accent-subtle)

  .btn:disabled
    opacity: 0.5
    cursor: default

  .told
    font-size: var(--fs-sm)

  // a picture chosen: an accent edge, and its place in the order told in its corner
  .cell[aria-pressed="true"]
    border-color: var(--c-accent)

    // over the picture, apart from the ring of the keys outside it
    &::after
      position: absolute
      inset: 0
      border: 3px solid var(--c-accent)
      border-radius: inherit
      content: ""
      pointer-events: none

  .order
    position: absolute
    top: 4px
    left: 4px
    min-width: 20px
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-accent)
    color: var(--c-surface-raised)
    font-size: var(--fs-xs)
    font-weight: 600
    text-align: center

  // what is done with the pictures chosen stays at the foot of the window while the shelf
  // goes by under it
  .chosen
    position: sticky
    bottom: 0
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)

  .count
    margin-right: auto
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums
</style>
