<script lang="ts">
  // The album at a path of its own: the pictures kept, the last put in first, narrowed by labels
  // (every one chosen) and by kind, read on as far as wanted. Some are chosen, to put labels on
  // or to take out of the album; the labels are renamed and let go of here too.
  import { tick, untrack } from "svelte";

  import {
    fetchAlbum,
    finalSmall,
    type AlbumEntry,
    type FinalKind,
  } from "./api";
  import { album } from "./album.svelte";
  import Icon from "./Icon.svelte";
  import { labeling } from "./labeling.svelte";
  import LabelsDialog from "./LabelsDialog.svelte";
  import { loadModels, models } from "./models.svelte";
  import { selection } from "./selection.svelte";
  import { KIND_NAMES, markOf } from "./shelf";

  let { onopen }: { onopen: (id: number) => void } = $props();

  /** How many pictures are read at a time. */
  const PAGE = 60;
  let pictures = $state<AlbumEntry[]>([]);
  let total = $state(0);
  let chosenLabels = $state<number[]>([]);
  let kind = $state<FinalKind | null>(null);
  let reading = $state<"loading" | "ready" | "error">("loading");
  let more = $state(false);
  let managing = $state(false);
  let title = $state<HTMLElement | undefined>();
  let current = $state<number | null>(null);

  async function load(from = 0) {
    if (from === 0) {
      reading = pictures.length === 0 ? "loading" : reading;
    }
    more = from > 0;
    try {
      const page = await fetchAlbum(
        chosenLabels,
        from,
        Math.max(PAGE, from === 0 ? pictures.length : PAGE),
        kind,
      );
      pictures = from === 0 ? page.pictures : [...pictures, ...page.pictures];
      total = page.total;
      album.shown = pictures;
      album.shownTotal = total;
      reading = "ready";
    } catch {
      reading = "error";
    } finally {
      more = false;
    }
  }

  $effect(() => {
    title?.focus({ preventScroll: true });
    void loadModels();
    return () => selection.stop();
  });

  // read again as the labels or what the album holds change, and as the narrowing does
  $effect(() => {
    void album.count;
    void album.labels;
    void chosenLabels;
    void kind;
    untrack(() => void load());
  });

  /** Where the keys were among the pictures: once that picture goes, the one in its place
   * takes the keys. */
  let place = $state(0);
  const focused = $derived(
    pictures.some((one) => one.id === current)
      ? current
      : (pictures[Math.min(place, pictures.length - 1)]?.id ?? null),
  );

  function toggleLabel(id: number) {
    chosenLabels = chosenLabels.includes(id)
      ? chosenLabels.filter((one) => one !== id)
      : [...chosenLabels, id];
  }

  /** A press opens the picture, or while choosing, chooses it. */
  function press(id: number) {
    if (selection.on) {
      selection.toggle(id);
    } else {
      onopen(id);
    }
  }

  /** Takes the pictures chosen out of the album (asking first when labels go with them);
   * the choosing is over once they went. */
  async function takeOut() {
    await album.out([...selection.ids], (out) => {
      if (out) {
        stopChoosing();
      }
    });
  }

  function stopChoosing() {
    selection.stop();
    void tick().then(() =>
      document
        .querySelector<HTMLElement>('.album-screen [data-cell][tabindex="0"]')
        ?.focus(),
    );
  }
</script>

<div class="album-screen" data-screen="album">
  <div class="head">
    <h1 tabindex="-1" bind:this={title}>アルバム</h1>
    <select
      class="kind"
      aria-label="アルバムの絵の種類"
      value={kind ?? ""}
      onchange={(event) =>
        (kind =
          event.currentTarget.value === ""
            ? null
            : (event.currentTarget.value as FinalKind))}
    >
      <option value="">すべて</option>
      {#each Object.entries(KIND_NAMES) as [one, label] (one)}
        <option value={one}>{label}</option>
      {/each}
    </select>
    <button
      class="btn small"
      type="button"
      aria-pressed={selection.on}
      data-choose
      onclick={() => (selection.on ? stopChoosing() : selection.start())}
    >
      選ぶ
    </button>
    <button
      class="btn small"
      type="button"
      data-manage
      onclick={() => (managing = true)}>ラベルを整える</button
    >
  </div>
  {#if album.labels.length > 0}
    <!-- the labels to narrow by: pictures that bear every one chosen -->
    <div class="filter" role="group" aria-label="ラベルで絞る">
      {#each album.labels as label (label.id)}
        <button
          class="chip"
          type="button"
          aria-pressed={chosenLabels.includes(label.id)}
          onclick={() => toggleLabel(label.id)}
        >
          {label.name}<span class="count">{label.count}</span>
        </button>
      {/each}
    </div>
  {/if}
  {#if album.failed !== null}
    <p class="error" role="alert">できませんでした: {album.failed}</p>
  {/if}
  {#if reading === "loading"}
    <p class="muted">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if reading === "error"}
    <p class="muted">
      読み込めませんでした
      <button class="btn" type="button" onclick={() => void load()}
        >再試行</button
      >
    </p>
  {:else if pictures.length === 0}
    <p class="muted">
      {chosenLabels.length > 0 || kind !== null
        ? "当てはまる絵はありません"
        : "アルバムはまだ空です。棚の絵で s を押すか、星のボタンで入れられます"}
    </p>
  {:else}
    <ul class="cells grid" data-region="album">
      {#each pictures as picture (picture.id)}
        {@const at = selection.ids.indexOf(picture.id)}
        <li>
          <button
            class="cell"
            type="button"
            data-cell
            data-id={picture.id}
            data-album
            tabindex={picture.id === focused ? 0 : -1}
            aria-pressed={selection.on ? at >= 0 : undefined}
            aria-label="{markOf(picture, models.list)} {picture.id}{(
              picture.labels ?? []
            ).length > 0
              ? `（${(picture.labels ?? []).map((label) => label.name).join('・')}）`
              : ''}{at >= 0 ? `（${at + 1}番目に選択）` : ''}"
            onclick={() => press(picture.id)}
            onfocus={() => {
              current = picture.id;
              place = pictures.indexOf(picture);
            }}
          >
            <img
              class="checker"
              src={finalSmall(picture.id)}
              alt=""
              loading="lazy"
            />
            {#if (picture.labels ?? []).length > 0}
              <span class="mark" aria-hidden="true"
                >{(picture.labels ?? [])[0].name}{(picture.labels ?? [])
                  .length > 1
                  ? ` +${(picture.labels ?? []).length - 1}`
                  : ""}</span
              >
            {/if}
            {#if at >= 0}
              <span class="order" aria-hidden="true">{at + 1}</span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
    {#if pictures.length < total}
      <button
        class="btn more"
        type="button"
        aria-busy={more}
        disabled={more}
        onclick={() => void load(pictures.length)}>続きを読み込む</button
      >
    {:else}
      <p class="muted">ここまで（{total}枚）</p>
    {/if}
  {/if}
  {#if selection.on}
    <div class="chosen" role="group" aria-label="選んだ絵">
      <span class="count-chosen" role="status"
        >{selection.ids.length}枚を選択</span
      >
      <button
        class="btn"
        type="button"
        data-label
        disabled={selection.ids.length === 0}
        onclick={() => labeling.open(selection.ids)}>ラベル…</button
      >
      <button
        class="btn"
        type="button"
        data-take-out
        disabled={selection.ids.length === 0}
        onclick={() => void takeOut()}>アルバムから外す</button
      >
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

{#if managing}
  <LabelsDialog
    onclose={() => {
      managing = false;
      void tick().then(() =>
        document.querySelector<HTMLElement>("[data-manage]")?.focus(),
      );
    }}
  />
{/if}

<style lang="sass">
  .album-screen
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

  .small
    padding: var(--sp-1) var(--sp-2)
    font-size: var(--fs-sm)

  .btn[aria-pressed="true"], .chip[aria-pressed="true"]
    border-color: var(--c-accent)
    background: var(--c-accent-subtle)

  .btn:disabled
    opacity: 0.5
    cursor: default

  // the labels to narrow by, each with how many pictures bear it
  .filter
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .chip
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 32px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)
    cursor: pointer

  .count
    color: var(--c-muted)
    font-variant-numeric: tabular-nums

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

  .grid
    display: grid
    grid-template-columns: repeat(auto-fill, 128px)
    gap: var(--sp-2)

  .cell
    width: 128px
    height: 128px

    img
      width: auto
      height: auto
      max-width: 100%
      max-height: 100%

    &[aria-pressed="true"]
      border-color: var(--c-accent)

      &::after
        position: absolute
        inset: 0
        border: 3px solid var(--c-accent)
        border-radius: inherit
        content: ""
        pointer-events: none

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

  .more
    align-self: flex-start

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

  .count-chosen
    margin-right: auto
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums
</style>
