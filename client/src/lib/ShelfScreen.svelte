<script lang="ts">
  // The shelf at a path of its own: every finished picture, the newest first, of one kind when
  // asked, read on as far as wanted; the keys move among them as among the cells of the gachas.
  // Some of them are chosen, in order, to do one thing with them all.
  import { tick } from "svelte";

  import { finalSmall, type Final, type FinalKind, type ToolWork } from "./api";
  import { bundling } from "./bundling.svelte";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import ImportButton from "./ImportButton.svelte";
  import { imports } from "./imports.svelte";
  import { loadModels } from "./models.svelte";
  import { selection } from "./selection.svelte";
  import ActionMenu from "./ActionMenu.svelte";
  import type { Choice } from "./actionMenu";
  import { applyChoice, bundleChoice, toolChoices } from "./imageActions";
  import MenuTold from "./MenuTold.svelte";
  import { album } from "./album.svelte";
  import { labeling } from "./labeling.svelte";
  import HoldNotice from "./HoldNotice.svelte";
  import { models } from "./models.svelte";
  import { working } from "./working.svelte";
  import { applying } from "./applying.svelte";
  import { kindOf, KIND_NAMES, markOf, sizeOf } from "./shelf";
  import ThumbSizes from "./ThumbSizes.svelte";
  import { stateName } from "./words";

  let {
    onopen,
    onmenu,
  }: {
    onopen: (id: number) => void;
    /** Asks for the menu of a picture, by the pointer or by a key. */
    onmenu?: (event: MouseEvent | KeyboardEvent, final: Final) => void;
  } = $props();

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
    return [
      ...toolChoices(
        models.tools,
        working.sending,
        (does) => void toolOn(does),
        none,
      ),
      applyChoice(() => applying.open([...selection.ids], "shelf"), none),
      {
        label: "キャラクターにする",
        mark: "data-create",
        run: () => bundling.create(selection.ids, "shelf"),
        why: none,
        apart: true,
      },
      bundleChoice(
        () => bundling.add(selection.ids, "shelf"),
        "data-add",
        none,
      ),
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

  /** The shape of a picture, its width to its height: its cell is as wide as that makes it. */
  function shape(final: Final): string {
    const { width, height } = sizeOf(final);
    return `${width} / ${height}`;
  }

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

<div class="screen shelf-screen" data-screen="shelf">
  <div class="screen-bar">
    <h1 tabindex="-1" bind:this={title}>棚</h1>
    <select
      class="compact"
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
    <div class="end">
      <ThumbSizes />
      <ImportButton />
      <button
        class="btn compact"
        type="button"
        aria-pressed={selection.on}
        data-choose
        onclick={() => (selection.on ? stopChoosing() : selection.start())}
      >
        選ぶ
      </button>
    </div>
  </div>
  <HoldNotice />
  {#each imports.failures as why (why)}
    <p class="msg error" role="alert">取り込めませんでした: {why}</p>
  {/each}
  {#if told !== null}
    <p class="msg told" role="status">{told}</p>
  {/if}
  {#if album.failed !== null}
    <p class="msg error" role="alert">できませんでした: {album.failed}</p>
  {/if}
  <MenuTold />
  {#each [applying.told, working.told, bundling.told] as said, index (index)}
    {#if said?.from === "shelf"}
      <p
        class="msg {said.failed ? 'error' : 'told'}"
        role={said.failed ? "alert" : "status"}
      >
        {said.text}
      </p>
    {/if}
  {/each}
  {#if feed.state === "ready" && feed.finals.length === 0}
    <p class="msg">
      {feed.finalKind === null
        ? "棚はまだ空です。候補を描画するか、絵を取り込むとここに並びます"
        : `${KIND_NAMES[feed.finalKind]}の絵はまだありません`}
    </p>
  {:else}
    <ul class="cells rows" data-region="finals">
      {#each feed.finals as final (final.id)}
        {@const at = selection.ids.indexOf(final.id)}
        <li style:--ratio={shape(final)}>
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
            oncontextmenu={(event) => onmenu?.(event, final)}
            onkeydown={(event) => onmenu?.(event, final)}
          >
            {#if final.state === "done"}
              <img
                class="checker"
                src={finalSmall(final.id)}
                alt=""
                width={sizeOf(final).width}
                height={sizeOf(final).height}
                loading="lazy"
                decoding="async"
              />
            {:else if final.state === "running"}
              <span class="spinner" aria-hidden="true"></span>
            {:else if final.state === "waiting"}
              <span aria-hidden="true"><Icon name="clock" /></span>
            {:else if final.state === "failed"}
              <span class="failed" aria-hidden="true">
                <Icon name="triangle-alert" />
                <span class="why">{final.error ?? "失敗"}</span>
              </span>
            {:else}
              <span aria-hidden="true">取り消し</span>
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
      <p class="msg" role="status">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if feed.moreFinals}
      <button class="btn more" type="button" onclick={() => void more()}
        >続きを読み込む</button
      >
    {:else if feed.finals.length > 0}
      <p class="msg">ここまで（{feed.finals.length}枚）</p>
    {/if}
    {#if failed !== null}
      <p class="msg error" role="alert">読み込めませんでした: {failed}</p>
    {/if}
  {/if}
  {#if selection.on}
    <!-- what ends choosing and how many; the album at hand, its labels beside it, the rest
         under 使う -->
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
        data-to-album
        disabled={selection.ids.length === 0}
        onclick={() => void toAlbum()}
      >
        アルバムへ
      </button>
      <button
        class="btn compact"
        type="button"
        data-label
        disabled={selection.ids.length === 0}
        onclick={() => labeling.open(selection.ids)}
      >
        ラベル…
      </button>
      <ActionMenu label="使う" id="chosen-choices" choices={others} />
    </div>
  {/if}
</div>

<style lang="sass">
  .more
    align-self: flex-start
</style>
