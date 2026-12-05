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
  import MenuTold from "./MenuTold.svelte";
  import { loadModels, models } from "./models.svelte";
  import { selection } from "./selection.svelte";
  import { KIND_NAMES, markOf, sizeOf } from "./shelf";
  import ThumbSizes from "./ThumbSizes.svelte";

  let {
    onopen,
    onmenu,
  }: {
    onopen: (id: number) => void;
    /** Asks for the menu of a picture, by the pointer or by a key. */
    onmenu?: (event: MouseEvent | KeyboardEvent, picture: AlbumEntry) => void;
  } = $props();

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

<div class="screen album-screen" data-screen="album">
  <div class="screen-bar">
    <h1 tabindex="-1" bind:this={title}>アルバム</h1>
    <select
      class="compact"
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
    <div class="end">
      <ThumbSizes />
      <button
        class="btn compact"
        type="button"
        aria-pressed={selection.on}
        data-choose
        onclick={() => (selection.on ? stopChoosing() : selection.start())}
      >
        選ぶ
      </button>
      <button
        class="icon-btn"
        type="button"
        data-manage
        aria-label="ラベルを整える"
        title="ラベルを整える"
        onclick={() => (managing = true)}
      >
        <Icon name="tags" />
      </button>
    </div>
  </div>
  {#if album.labels.length > 0}
    <!-- the labels to narrow by: pictures that bear every one chosen -->
    <div class="filter" role="group" aria-label="ラベルで絞る">
      {#each album.labels as label (label.id)}
        <button
          class="pill"
          type="button"
          aria-pressed={chosenLabels.includes(label.id)}
          onclick={() => toggleLabel(label.id)}
        >
          <span class="word" title={label.name}>{label.name}</span><span
            class="count">{label.count}</span
          >
        </button>
      {/each}
    </div>
  {/if}
  {#if album.failed !== null}
    <p class="msg error" role="alert">できませんでした: {album.failed}</p>
  {/if}
  <MenuTold />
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
  {:else if pictures.length === 0}
    <p class="msg">
      {chosenLabels.length > 0 || kind !== null
        ? "当てはまる絵はありません"
        : "アルバムはまだ空です。棚の絵で s を押すか、星のボタンで入れられます"}
    </p>
  {:else}
    <ul class="cells rows" data-region="album">
      {#each pictures as picture (picture.id)}
        {@const at = selection.ids.indexOf(picture.id)}
        {@const size = sizeOf(picture)}
        <li style:--ratio="{size.width} / {size.height}">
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
            oncontextmenu={(event) => onmenu?.(event, picture)}
            onkeydown={(event) => onmenu?.(event, picture)}
          >
            <img
              class="checker"
              src={finalSmall(picture.id)}
              alt=""
              width={size.width}
              height={size.height}
              loading="lazy"
              decoding="async"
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
      <p class="msg">ここまで（{total}枚）</p>
    {/if}
  {/if}
  {#if selection.on}
    <div class="selection-bar" role="group" aria-label="選んだ絵">
      <button
        class="icon-btn"
        type="button"
        aria-label="選ぶのをやめる"
        title="選ぶのをやめる"
        onclick={stopChoosing}
      >
        <Icon name="x" />
      </button>
      <span class="count" role="status">{selection.ids.length}枚を選択</span>
      <button
        class="btn primary compact"
        type="button"
        data-label
        disabled={selection.ids.length === 0}
        onclick={() => labeling.open(selection.ids)}>ラベル…</button
      >
      <button
        class="btn danger compact"
        type="button"
        data-take-out
        disabled={selection.ids.length === 0}
        onclick={() => void takeOut()}>アルバムから外す</button
      >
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
  // the labels to narrow by, each with how many pictures bear it
  .filter
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .more
    align-self: flex-start
</style>
