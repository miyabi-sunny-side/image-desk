<script lang="ts">
  // The tags by their categories, for the words one does not remember: a category or a slot of
  // it, and its words the most used first. A word chosen goes into the prompt field used last,
  // at its caret, as a candidate chosen does; a word already there is marked, and chosen again
  // comes out. The panel stays open beside the form, so that the prompt stays in sight: in the
  // place of the pictures in a wide window, its words in columns; at the bottom of a narrow
  // one (DESIGN.md, 語を選ぶ面).
  import { tick } from "svelte";

  import {
    LISTED,
    findTags,
    listTags,
    type ListedTag,
    type Lora,
    type TagCompletion,
  } from "./api";
  import { dictionary } from "./dictionary.svelte";
  import { form } from "./draft.svelte";
  import { edit } from "./edit.svelte";
  import { write } from "./editing";
  import { fields } from "./fields.svelte";
  import Icon from "./Icon.svelte";
  import OverrideEditor from "./OverrideEditor.svelte";
  import { overrides } from "./overrides.svelte";
  import { panels } from "./panels.svelte";
  import { loras } from "./loras.svelte";
  import { chosenFamily, familyLabel } from "./models.svelte";
  import {
    added,
    loraTriggers,
    lorasIn,
    names,
    removed,
    removedLora,
  } from "./prompting";
  import { go, router } from "./router.svelte";
  import { categoryName, slotName } from "./slots";
  import { postCount } from "./words";

  /** A category, or a slot of one, or the LoRAs: what the words are of. */
  interface Place {
    kind: "category" | "slot" | "lora";
    id: string;
  }

  /** The LoRAs, at the head of the places. */
  const LORAS: Place = { kind: "lora", id: "lora" };

  type Word = ListedTag | TagCompletion;

  /** Where the panel was and how wide it looked, kept in the browser. */
  const KEPT = "image-desk:tag-browser";
  /** The slot the panel begins with the first time. */
  const FIRST = "appearance:hair";

  function remembered(): { place: string | null; everywhere: boolean } {
    try {
      const kept = JSON.parse(window.localStorage.getItem(KEPT) ?? "{}");
      return {
        place: typeof kept.place === "string" ? kept.place : null,
        everywhere: kept.everywhere === true,
      };
    } catch {
      return { place: null, everywhere: false };
    }
  }

  function remember(kept: { place: string; everywhere: boolean }) {
    try {
      window.localStorage.setItem(KEPT, JSON.stringify(kept));
    } catch {
      // keeping it is best-effort
    }
  }

  /** How long typing rests before the words are read again, in milliseconds. */
  const REST = 120;

  let place = $state<Place | null>(null);
  let words = $state<Word[]>([]);
  let total = $state(0);
  let reading = $state<"loading" | "ready" | "error">("loading");
  /** Whether more of the words are being read. */
  let loadingMore = $state(false);
  let typed = $state("");
  /** Whether what is typed is looked for in the whole dictionary, not the place alone. */
  let everywhere = $state(remembered().everywhere);
  /** The word the keys are on. */
  let cursor = $state(0);
  /** The tag whose override is open, null for a word of one's own to make. */
  let editing = $state<string | null | undefined>(undefined);
  let panel = $state<HTMLElement | undefined>();
  let asked = 0;
  let asking: AbortController | null = null;

  const none = $derived(
    dictionary.state === "ready" && dictionary.status?.installed === null,
  );
  const places = $derived([
    LORAS,
    ...overrides.categories.flatMap((category): Place[] => [
      { kind: "category", id: category.id },
      ...category.slots.map((slot): Place => ({ kind: "slot", id: slot.id })),
    ]),
  ]);

  const onLoras = $derived(place?.kind === "lora");
  /** The LoRAs of the family of the model chosen in the active form, narrowed by what is typed. */
  const family = $derived(
    router.screen === "edit" ? (edit.model?.family ?? null) : chosenFamily(),
  );
  const loraRows = $derived(
    loras
      .usable(family)
      .filter((lora) =>
        `${lora.name} ${lora.title}`
          .toLowerCase()
          .includes(typed.trim().toLowerCase()),
      ),
  );
  /** The LoRAs the prompt names already: a LoRA goes into the prompt, never the negative. */
  const heldLoras = $derived(lorasIn(fields.values.positive));
  /** How many rows the words show. */
  const count = $derived(onLoras ? loraRows.length : words.length);
  /** The tags the field the words go to names already. */
  const held = $derived(names(fields.values[fields.last]));
  const searching = $derived(everywhere && typed.trim() !== "");

  // the categories, read again with the dictionary, and the first slot to begin with
  const inUse = $derived(dictionary.status?.installed?.built ?? null);
  $effect(() => {
    void inUse;
    void overrides.loadCategories().then(() => {
      if (
        place === null ||
        !places.some((one) => one.kind === place?.kind && one.id === place.id)
      ) {
        // where it was last, else the hair of the appearance to begin with
        const was = remembered().place;
        place =
          places.find((one) => `${one.kind}:${one.id}` === was) ??
          places.find((one) => one.id === FIRST) ??
          places.find((one) => one.kind === "slot") ??
          LORAS;
      }
    });
  });

  // where it is and how wide it looks, for the next time it opens
  $effect(() => {
    if (place !== null) {
      remember({ place: `${place.kind}:${place.id}`, everywhere });
    }
  });

  // the words of the place, narrowed by what is typed once typing rests
  $effect(() => {
    void place;
    void typed;
    void everywhere;
    const timer = setTimeout(() => void read(false), REST);
    return () => clearTimeout(timer);
  });

  // in a narrow window the field the words go to is brought into sight above the panel
  $effect(() => {
    if (window.matchMedia?.("(max-width: 1023px)").matches) {
      const field = fields.element();
      if (field !== null) {
        const top = field.getBoundingClientRect().top + window.scrollY;
        window.scrollTo({ top: Math.max(top - 96, 0) });
      }
    }
  });

  // the panel takes the keys once there is a place to put them on
  let welcomed = false;
  $effect(() => {
    const first = place;
    if (welcomed || panel === undefined || (first === null && !none)) {
      return;
    }
    welcomed = true;
    void tick().then(() =>
      (
        placeButton(first) ?? panel?.querySelector<HTMLElement>("a, button")
      )?.focus(),
    );
  });

  /** Reads the words of the place, or what is typed in the whole dictionary; `more` reads the
   * next of them. An answer to what was asked before is let go. */
  async function read(more: boolean) {
    asking?.abort();
    const mine = new AbortController();
    asking = mine;
    asked += 1;
    const turn = asked;
    if (!more) {
      reading = "loading";
    }
    try {
      if (place?.kind === "lora" && !searching) {
        // the LoRAs are the page's, read by their own
        words = [];
        total = 0;
      } else if (searching) {
        const found = await findTags(typed, mine.signal);
        if (turn !== asked) {
          return;
        }
        words = found;
        total = found.length;
      } else if (place !== null) {
        const of =
          place.kind === "slot" ? { slot: place.id } : { category: place.id };
        const answer = await listTags(
          of,
          typed,
          more ? words.length : 0,
          mine.signal,
        );
        if (turn !== asked) {
          return;
        }
        words = more ? [...words, ...answer.tags] : answer.tags;
        total = answer.total;
      } else {
        words = [];
        total = 0;
      }
      if (!more) {
        cursor = 0;
      }
      reading = "ready";
    } catch {
      if (turn === asked && !mine.signal.aborted) {
        reading = "error";
      }
    }
  }

  /** Closes the panel; the keys go back to what opened it, else to the field. */
  function close() {
    panels.closeTags();
  }

  /** Puts `lora` into the prompt at its caret, with its trained words, or takes it out with
   * them when it is there. */
  function toggleLora(lora: Lora, index: number) {
    const field = fields.element("positive");
    if (field === null) {
      return;
    }
    const words = loraTriggers(lora);
    const edit = heldLoras.has(lora.name.toLowerCase())
      ? removedLora(field.value, lora.name, words)
      : added(field.value, field.selectionStart, lora.insert);
    if (edit !== null) {
      write(field, edit);
    }
    cursor = index;
    void tick().then(() => wordButton(index)?.focus());
  }

  /** Puts `word` into the field used last at its caret, or takes it out when it is there. */
  function toggle(word: Word, index: number) {
    const field = fields.element();
    if (field === null) {
      return;
    }
    const edit = held.has(word.name)
      ? removed(field.value, word.name)
      : added(field.value, field.selectionStart, word.insert);
    if (edit !== null) {
      write(field, edit);
    }
    // the panel keeps the keys, to choose on
    cursor = index;
    void tick().then(() => wordButton(index)?.focus());
  }

  async function loadMore() {
    const from = words.length;
    loadingMore = true;
    await read(true);
    loadingMore = false;
    cursor = Math.min(from, words.length - 1);
    await tick();
    wordButton(cursor)?.focus();
  }

  function placeButton(of: Place | null): HTMLElement | null {
    if (of === null || panel === undefined) {
      return null;
    }
    return panel.querySelector<HTMLElement>(
      `[data-place="${of.kind}:${of.id}"]`,
    );
  }

  function wordButton(index: number): HTMLElement | null {
    return panel?.querySelector<HTMLElement>(`[data-word="${index}"]`) ?? null;
  }

  /** Moves the keys `by` places, the words following. */
  function movePlace(by: number) {
    const at = places.findIndex(
      (one) => one.kind === place?.kind && one.id === place?.id,
    );
    const to = places[Math.min(Math.max(at + by, 0), places.length - 1)];
    if (to === undefined) {
      return;
    }
    place = to;
    void tick().then(() => placeButton(to)?.focus());
  }

  /** How many words a row holds, as they are laid out: one where they are not laid out. */
  function columns(): number {
    const all = [
      ...(panel?.querySelectorAll<HTMLElement>("[data-word]") ?? []),
    ];
    const first = all[0]?.getBoundingClientRect();
    if (first === undefined || first.width === 0) {
      return 1;
    }
    return Math.max(
      1,
      all.filter(
        (one) => Math.abs(one.getBoundingClientRect().top - first.top) < 1,
      ).length,
    );
  }

  /** Moves the keys `by` words; past the last, to reading more of them. */
  function moveWord(by: number) {
    const more = panel?.querySelector<HTMLElement>("[data-more]");
    if (by > 0 && cursor + by > count - 1 && more != null) {
      more.focus();
      return;
    }
    cursor = Math.min(Math.max(cursor + by, 0), count - 1);
    wordButton(cursor)?.focus();
  }

  function intoWords() {
    if (count > 0) {
      wordButton(Math.min(cursor, count - 1))?.focus();
    }
  }

  function onkeydown(event: KeyboardEvent) {
    // the scope of the filter, wherever the keys are in the panel (Option+S on macOS)
    if (
      event.altKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      event.code === "KeyS" &&
      !event.isComposing
    ) {
      event.preventDefault();
      everywhere = !everywhere;
      return;
    }
    if (event.isComposing || event.altKey || event.metaKey) {
      return;
    }
    const target = event.target instanceof HTMLElement ? event.target : null;
    const key = event.key;
    const filter = target?.id === "tag-browser-filter";
    if (key === "Escape") {
      event.preventDefault();
      if (filter && typed !== "") {
        typed = "";
      } else {
        close();
      }
      return;
    }
    if (filter) {
      if (key === "ArrowDown" || key === "Enter") {
        event.preventDefault();
        intoWords();
      }
      return;
    }
    if (event.ctrlKey || target?.closest("input, select, textarea")) {
      return;
    }
    const inPlaces = target?.dataset.place !== undefined;
    const inWords =
      target?.dataset.word !== undefined || target?.dataset.more !== undefined;
    const down = key === "j" || key === "ArrowDown";
    const up = key === "k" || key === "ArrowUp";
    const handled = (() => {
      if (key === "/") {
        document.getElementById("tag-browser-filter")?.focus();
        return true;
      }
      if (inPlaces) {
        if (down || up) {
          movePlace(down ? 1 : -1);
          return true;
        }
        if (key === "l" || key === "ArrowRight" || key === "Enter") {
          intoWords();
          return true;
        }
      }
      if (inWords) {
        // a row up or down; along the row, and from its first word back to the places
        const wide = columns();
        if (down || up) {
          if (target?.dataset.more !== undefined && up) {
            wordButton(cursor)?.focus();
          } else {
            moveWord(down ? wide : -wide);
          }
          return true;
        }
        if (key === "h" || key === "ArrowLeft") {
          if (target?.dataset.word !== undefined && cursor % wide !== 0) {
            moveWord(-1);
          } else {
            placeButton(place)?.focus();
          }
          return true;
        }
        if (
          (key === "l" || key === "ArrowRight") &&
          target?.dataset.word !== undefined &&
          cursor % wide !== wide - 1 &&
          cursor < count - 1
        ) {
          moveWord(1);
          return true;
        }
        if (key === "e" && target?.dataset.word !== undefined && !onLoras) {
          cursor = Number(target.dataset.word);
          editing = words[cursor]?.name ?? undefined;
          return true;
        }
      }
      return false;
    })();
    // the keys of the gachas do not reach past the panel
    if (handled || OWN.has(key)) {
      event.preventDefault();
    }
  }

  /** The keys the panel keeps from the page, whatever they do in it. */
  const OWN = new Set([
    "h",
    "j",
    "k",
    "l",
    "e",
    "f",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
  ]);

  function edited() {
    const name = editing;
    editing = undefined;
    void overrides.loadCategories();
    void read(false).then(async () => {
      const at = words.findIndex((word) => word.name === name);
      if (at >= 0) {
        cursor = at;
      }
      await tick();
      (name === null || at < 0
        ? panel?.querySelector<HTMLElement>("[data-make]")
        : wordButton(at)
      )?.focus();
    });
  }

  function placeName(of: Place): string {
    switch (of.kind) {
      case "lora":
        return "LoRA";
      case "category":
        return categoryName(of.id);
      default:
        return slotName(of.id);
    }
  }
</script>

<div
  class="tag-browser"
  role="dialog"
  aria-modal="false"
  aria-label="分類から語を選ぶ"
  tabindex="-1"
  bind:this={panel}
  {onkeydown}
>
  <div class="head">
    <h2 class="title">語を選ぶ</h2>
    <span class="target"
      >{onLoras || fields.last === "positive"
        ? router.screen === "edit"
          ? "指示"
          : "プロンプト"
        : "ネガティブ"}へ</span
    >
    <button
      class="icon-btn"
      type="button"
      data-make
      aria-label="自分の語を作る"
      title="自分の語を作る"
      onclick={() => (editing = null)}
    >
      <Icon name="plus" />
    </button>
    <button
      class="icon-btn"
      type="button"
      aria-label="閉じる"
      title="閉じる"
      onclick={close}
    >
      <Icon name="x" />
    </button>
  </div>
  {#if none}
    <p class="empty">
      辞典を取得すると、分類から語を選べます。<a
        href="/settings"
        onclick={(event) => {
          event.preventDefault();
          panels.tags = false;
          go("settings");
        }}>設定を開く</a
      >
    </p>
  {/if}
  <div class="filter">
    <input
      id="tag-browser-filter"
      type="search"
      autocomplete="off"
      spellcheck="false"
      placeholder="絞り込む"
      aria-label="語を絞り込む"
      bind:value={typed}
    />
    <div class="scope" role="group" aria-label="絞り込む範囲">
      <button
        type="button"
        aria-pressed={!everywhere}
        onclick={() => (everywhere = false)}>この区分</button
      >
      <button
        type="button"
        aria-pressed={everywhere}
        onclick={() => (everywhere = true)}>辞典全体</button
      >
    </div>
  </div>
  <div class="panes">
    <ul class="places" aria-label="分類と区分">
      {#each places as one (`${one.kind}:${one.id}`)}
        <li class={one.kind}>
          <button
            type="button"
            data-place="{one.kind}:{one.id}"
            tabindex={one.kind === place?.kind && one.id === place?.id ? 0 : -1}
            aria-current={one.kind === place?.kind && one.id === place?.id
              ? "true"
              : undefined}
            onclick={() => (place = one)}>{placeName(one)}</button
          >
        </li>
      {/each}
    </ul>
    <div class="words" aria-busy={reading === "loading"}>
      {#if onLoras && !searching}
        {#if loraRows.length === 0}
          <p class="state-line">
            {family === null
              ? "モデルを選ぶと、その系統のLoRAが出ます"
              : typed.trim() === ""
                ? `${familyLabel(family)}のLoRAはありません`
                : "当たるLoRAがありません"}
            <a
              href="/loras"
              onclick={(event) => {
                event.preventDefault();
                panels.tags = false;
                go("loras");
              }}>LoRAの画面を開く</a
            >
          </p>
        {/if}
        <ul aria-label="LoRA">
          {#each loraRows as lora, index (lora.id)}
            <li>
              <button
                class="word"
                type="button"
                data-word={index}
                tabindex={index === cursor ? 0 : -1}
                aria-pressed={heldLoras.has(lora.name.toLowerCase())}
                onclick={() => toggleLora(lora, index)}
              >
                <span class="mark" aria-hidden="true"
                  >{#if heldLoras.has(lora.name.toLowerCase())}<Icon
                      name="check"
                    />{/if}</span
                >
                <span class="names">
                  <span class="name">{lora.name}</span>
                  <span class="ja">{lora.title}</span>
                </span>
                <span class="about">
                  <span class="posts">強度 {lora.strength}</span>
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {:else if reading === "error"}
        <p class="state-line">
          読み込めませんでした
          <button class="btn" type="button" onclick={() => void read(false)}
            >再試行</button
          >
        </p>
      {:else if reading === "ready" && words.length === 0}
        <p class="state-line">
          {typed.trim() === "" ? "語がありません" : "当たる語がありません"}
        </p>
      {/if}
      <ul aria-label={searching ? "辞典全体で当たった語" : "語"}>
        {#each words as word, index (word.name)}
          <li>
            <button
              class="word"
              type="button"
              data-word={index}
              tabindex={index === cursor ? 0 : -1}
              aria-pressed={held.has(word.name)}
              onclick={() => toggle(word, index)}
            >
              <span class="mark" aria-hidden="true"
                >{#if held.has(word.name)}<Icon name="check" />{/if}</span
              >
              <span class="names">
                <span class="name">{word.insert}</span>
                {#if word.ja !== null}<span class="ja">{word.ja}</span>{/if}
              </span>
              <span class="about">
                {#if searching}<span>{slotName(word.slot)}</span>{/if}
                <span class="posts">{postCount(word.posts)}</span>
              </span>
            </button>
            <button
              class="icon-btn"
              type="button"
              tabindex="-1"
              aria-label="{word.insert}の上書きを開く"
              title="上書きを開く"
              onclick={() => {
                cursor = index;
                editing = word.name;
              }}
            >
              <Icon name="pencil" />
            </button>
          </li>
        {/each}
      </ul>
      {#if loadingMore}
        <p class="state-line" role="status">
          <span class="spinner" aria-hidden="true"></span>読み込み中…
        </p>
      {:else if !searching && words.length < total}
        <button
          class="btn more"
          type="button"
          data-more
          onclick={() => void loadMore()}
        >
          続きを読み込む<span class="rest">あと{total - words.length}</span>
        </button>
      {:else if !onLoras && !searching && total > LISTED && words.length >= total}
        <p class="state-line end">ここまで（{total}語）</p>
      {/if}
    </div>
  </div>
</div>

{#if editing !== undefined}
  <OverrideEditor name={editing} onclose={edited} />
{/if}

<style lang="sass">
  // beside the form, never over it: in the place of the pictures in a wide window, as high
  // as the window under the bar; a sheet at the bottom of a narrow one
  .tag-browser
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    color: var(--c-on-surface)

    @media (min-width: 1024px)
      position: sticky
      top: var(--bar-h)
      flex: 1
      min-width: 0
      height: calc(100dvh - var(--bar-h))
      padding: var(--sp-3) var(--sp-3) 0 var(--sp-4)

    @media (max-width: 1023px)
      position: fixed
      right: 0
      bottom: 0
      left: 0
      // under the bar at the top, so that its menu opens over the sheet
      z-index: 9
      height: var(--sheet-h)
      padding: var(--sp-2) var(--sp-2) 0 var(--sp-3)
      border-top: 1px solid var(--c-border)
      border-radius: 12px 12px 0 0
      background: var(--c-surface-raised)
      box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)

  .head
    display: flex
    align-items: center
    gap: var(--sp-2)

  .title
    margin: 0
    font-size: var(--fs-md)
    font-weight: 600

  .target
    flex: 1
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .empty
    margin: var(--sp-4) 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .filter
    display: flex
    gap: var(--sp-2)
    padding-right: var(--sp-1)

    input
      flex: 1
      min-width: 0
      min-height: 44px
      padding: var(--sp-2) var(--sp-3)
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-sm)
      background: var(--c-input)
      color: var(--c-on-surface)
      font: inherit

  // two choices side by side, the one in use pressed
  .scope
    display: flex
    flex-shrink: 0

    button
      min-height: 44px
      padding: 0 var(--sp-3)
      border: 1px solid var(--c-border)
      background: var(--c-surface-raised)
      color: var(--c-muted)
      font: inherit
      font-size: var(--fs-sm)
      cursor: pointer

      &:first-child
        border-radius: var(--radius-sm) 0 0 var(--radius-sm)

      &:last-child
        border-left: none
        border-radius: 0 var(--radius-sm) var(--radius-sm) 0

      &[aria-pressed="true"]
        background: var(--c-accent-subtle)
        color: var(--c-on-surface)
        font-weight: 600

  .panes
    display: grid
    flex: 1
    grid-template-columns: 13rem 1fr
    min-height: 0
    border-top: 1px solid var(--c-border)

    @media (max-width: 1023px)
      grid-template-columns: 6.5rem 1fr

  ul
    margin: 0
    padding: 0
    list-style: none

  .places, .words
    min-height: 0
    overflow-y: auto
    padding: var(--sp-1) 0 var(--sp-3)

  // the rings of the keys inside the buttons: the scrolling lists would cut them outside
  .places button, .word
    &:focus-visible
      outline-offset: -2px

  .places
    border-right: 1px solid var(--c-border)

    button
      width: 100%
      min-height: 36px
      padding: var(--sp-1) var(--sp-2)
      border: none
      border-radius: var(--radius-sm)
      background: transparent
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-sm)
      text-align: left
      cursor: pointer

      &:hover
        background: var(--c-hover-1)

      &[aria-current="true"]
        background: var(--c-hover-1)
        box-shadow: inset 2px 0 0 var(--c-accent)
        font-weight: 600

    // a category heads its slots
    .category button
      margin-top: var(--sp-2)
      color: var(--c-muted)
      font-size: var(--fs-xs)
      font-weight: 600

    .category:first-child button
      margin-top: 0

    .slot button
      padding-left: var(--sp-4)

  .words
    padding-left: var(--sp-1)

    li
      display: flex
      align-items: center
      min-width: 0

    // the room of a wide window is used: the words in as many columns as fit it
    @media (min-width: 1024px)
      padding-left: var(--sp-3)

      ul
        display: grid
        grid-template-columns: repeat(auto-fill, minmax(260px, 1fr))
        column-gap: var(--sp-4)

  .word
    display: flex
    flex: 1
    align-items: center
    gap: var(--sp-2)
    min-width: 0
    min-height: 44px
    padding: var(--sp-1) var(--sp-2)
    border: none
    border-radius: var(--radius-sm)
    background: transparent
    color: var(--c-on-surface)
    font: inherit
    text-align: left
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

  // a word in the field: marked by a check, not by colour alone
  .mark
    display: inline-flex
    flex-shrink: 0
    width: 18px
    color: var(--c-accent-text)

    :global(.icon)
      width: 18px
      height: 18px

  .names
    display: flex
    flex: 1
    flex-direction: column
    min-width: 0

  .name
    overflow-wrap: anywhere

  .ja
    overflow-wrap: anywhere
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .about
    display: flex
    flex-shrink: 0
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .more
    width: 100%
    margin-top: var(--sp-2)

  .rest
    margin-left: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .state-line
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin: var(--sp-3) var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
