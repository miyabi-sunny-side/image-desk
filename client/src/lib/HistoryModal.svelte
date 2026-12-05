<script lang="ts">
  // The prompts asked for before, found as a shell finds its history: every word typed narrows
  // them, the last used first. One chosen comes back into the form, the prompts alone or with
  // the model, size and count it was drawn with last; the browser's undo takes each field back
  // to what it held.
  import { tick, untrack } from "svelte";

  import {
    HISTORY_READ,
    deleteHistory,
    fetchHistory,
    finalSmall,
    type HistoryEntry,
  } from "./api";
  import ConfirmModal from "./ConfirmModal.svelte";
  import Icon from "./Icon.svelte";
  import { recalling } from "./keys";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import { onMac } from "./platform";
  import { when } from "./words";

  let {
    now,
    onrestore,
    onclose,
    first = "gacha",
  }: {
    now: number;
    /** The kind of prompts shown first: those of the desk the history opened on. */
    first?: "gacha" | "edit";
    /** Brings `entry` back into the form; `whole` with the model, size and count. */
    onrestore: (entry: HistoryEntry, whole: boolean) => void;
    onclose: () => void;
  } = $props();

  /** How long typing rests before the history is read again, in milliseconds. */
  const REST = 120;

  const mac = onMac();
  let kind = $state<"gacha" | "edit">(untrack(() => first));
  let typed = $state("");
  let entries = $state<HistoryEntry[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  /** Whether an answer is awaited. */
  let pending = $state(false);
  /** Whether more of them may be there. */
  let more = $state(false);
  let at = $state(0);
  let removing = $state<HistoryEntry | null>(null);
  let failed = $state<string | null>(null);
  let asked = 0;
  let asking: AbortController | null = null;

  $effect(() => {
    void typed;
    void kind;
    const timer = setTimeout(() => void read(false), REST);
    return () => clearTimeout(timer);
  });

  /** Reads what `typed` finds; `next` reads on after what is shown. An answer to what was typed
   * before is let go. */
  async function read(next: boolean) {
    asking?.abort();
    const mine = new AbortController();
    asking = mine;
    asked += 1;
    const turn = asked;
    pending = true;
    try {
      const found = await fetchHistory(
        typed,
        next ? entries.length : 0,
        mine.signal,
        kind,
      );
      if (turn !== asked) {
        return;
      }
      pending = false;
      entries = next ? [...entries, ...found] : found;
      more = found.length === HISTORY_READ;
      if (!next) {
        at = 0;
      }
      reading = "ready";
    } catch {
      if (turn === asked && !mine.signal.aborted) {
        pending = false;
        reading = "error";
      }
    }
  }

  function show(index: number) {
    at = Math.min(Math.max(index, 0), entries.length - 1);
    void tick().then(() =>
      document
        .getElementById(`history-${entries[at]?.id}`)
        ?.scrollIntoView?.({ block: "nearest" }),
    );
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.keyCode === 229) {
      return;
    }
    const act = recalling(event, mac);
    if (act === null) {
      return;
    }
    // a key of the history is never the browser's, with no entry to act on either
    event.preventDefault();
    if (entries.length === 0) {
      return;
    }
    const entry = entries[at];
    switch (act) {
      case "next":
        if (at === entries.length - 1 && more) {
          void read(true).then(() => show(at + 1));
        } else {
          show(at + 1);
        }
        return;
      case "previous":
        show(at - 1);
        return;
      case "restore":
      case "whole":
        onrestore(entry, act === "whole");
        return;
      case "remove":
        removing = entry;
        return;
    }
  }

  async function remove(entry: HistoryEntry) {
    removing = null;
    failed = null;
    try {
      await deleteHistory(entry.id);
      entries = entries.filter((one) => one.id !== entry.id);
      at = Math.min(at, entries.length - 1);
    } catch (error) {
      failed = error instanceof Error ? error.message : String(error);
    }
    await tick();
    document.getElementById("history-search")?.focus();
  }

  function modelName(id: string): string {
    return models.list.find((model) => model.id === id)?.name ?? id;
  }
</script>

<Modal title="プロンプト履歴" size="wide" {onclose}>
  <div class="history">
    <div class="kinds" role="group" aria-label="履歴の種類">
      <button
        type="button"
        aria-pressed={kind === "gacha"}
        onclick={() => (kind = "gacha")}>ガチャ</button
      >
      <button
        type="button"
        aria-pressed={kind === "edit"}
        onclick={() => (kind = "edit")}>加工</button
      >
    </div>
    <input
      id="history-search"
      type="search"
      role="combobox"
      autocomplete="off"
      spellcheck="false"
      placeholder="語で絞り込む"
      aria-label="履歴を絞り込む"
      aria-expanded="true"
      aria-controls="history-list"
      aria-activedescendant={entries[at] === undefined
        ? undefined
        : `history-${entries[at].id}`}
      data-autofocus
      bind:value={typed}
      {onkeydown}
    />
    {#if failed !== null}
      <p class="error" role="alert">消せませんでした: {failed}</p>
    {/if}
    {#if pending}
      <p class="state-line" role="status">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if reading === "error"}
      <p class="state-line">
        読み込めませんでした
        <button class="btn" type="button" onclick={() => void read(false)}
          >再試行</button
        >
      </p>
    {:else if reading === "ready" && entries.length === 0}
      <p class="state-line">
        {typed.trim() === ""
          ? "履歴はまだありません。回したプロンプトがここに残ります"
          : "当たる履歴がありません"}
      </p>
    {/if}
    <ul id="history-list" role="listbox" aria-label="履歴">
      {#each entries as entry, index (entry.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="history-{entry.id}"
          role="option"
          aria-selected={index === at}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => onrestore(entry, false)}
        >
          <span class="picture">
            {#if entry.picture !== null}
              <img src={entry.picture.url} alt="" loading="lazy" />
            {/if}
          </span>
          <span class="text">
            {#if entry.inputs !== undefined && entry.inputs.length > 0}
              <span
                class="inputs"
                aria-label="入力の絵 {entry.inputs.length}枚"
              >
                {#each entry.inputs.slice(0, 4) as input, index (index)}
                  <img src={finalSmall(input)} alt="" loading="lazy" />
                {/each}
                {#if entry.inputs.length > 4}<span class="rest"
                    >+{entry.inputs.length - 4}</span
                  >{/if}
              </span>
            {/if}
            <span class="prompt">{entry.positive}</span>
            {#if index === at && entry.negative !== ""}
              <span class="negative">ネガティブ: {entry.negative}</span>
            {/if}
            <span class="about">
              {#if entry.masked === false}差分{#if entry.strength !== undefined}（denoise
                  {entry.strength}）{/if}・{/if}{modelName(
                entry.model,
              )}・{entry.width}×{entry.height}・{when(
                entry.last_used,
                now,
              )}・{entry.uses}回
            </span>
          </span>
          <span class="actions">
            <button
              class="icon-btn"
              type="button"
              tabindex={index === at ? 0 : -1}
              aria-label="モデルと条件ごと戻す"
              title="モデルと条件ごと戻す"
              onclick={(event) => {
                event.stopPropagation();
                onrestore(entry, true);
              }}
            >
              <Icon name="undo-2" />
            </button>
            <button
              class="icon-btn danger"
              type="button"
              tabindex={index === at ? 0 : -1}
              aria-label="履歴から消す"
              title="履歴から消す"
              onclick={(event) => {
                event.stopPropagation();
                removing = entry;
              }}
            >
              <Icon name="trash" />
            </button>
          </span>
        </li>
      {/each}
    </ul>
    {#if more}
      <button class="btn more" type="button" onclick={() => void read(true)}
        >続きを読み込む</button
      >
    {/if}
  </div>
</Modal>

{#if removing !== null}
  {@const entry = removing}
  <ConfirmModal
    title="履歴から消す"
    message={`「${entry.positive.slice(0, 40)}」を履歴から消します。`}
    action="消す"
    onconfirm={() => void remove(entry)}
    onclose={() => {
      removing = null;
      document.getElementById("history-search")?.focus();
    }}
  />
{/if}

<style lang="sass">
  .history
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  // the kinds of the history side by side, the one shown pressed in
  .kinds
    display: flex
    align-self: flex-start
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    overflow: hidden

    button
      min-height: 32px
      padding: 0 var(--sp-3)
      border: none
      background: var(--c-surface-raised)
      color: var(--c-muted)
      font: inherit
      font-size: var(--fs-sm)
      cursor: pointer

      & + button
        border-left: 1px solid var(--c-border)

      &[aria-pressed="true"]
        background: var(--c-accent-subtle)
        color: var(--c-on-surface)
        font-weight: 600

  .inputs
    display: flex
    align-items: center
    gap: 2px

    img
      width: 24px
      height: 24px
      object-fit: cover
      border-radius: 2px

  .rest
    color: var(--c-muted)
    font-size: var(--fs-xs)

  input
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  ul
    margin: 0
    padding: 0
    list-style: none

  li
    display: flex
    align-items: center
    gap: var(--sp-3)
    min-height: 64px
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    // the entry chosen: what Enter brings back, told whole
    &[aria-selected="true"]
      background: var(--c-hover-1)
      box-shadow: inset 2px 0 0 var(--c-accent)

      .prompt
        display: block
        overflow: visible

      .about
        color: var(--c-on-surface)

  // a picture of it, else an empty square of the same size
  .picture
    flex-shrink: 0
    width: 56px
    height: 56px
    overflow: hidden
    border-radius: var(--radius-sm)
    background: var(--c-wash-base)

    img
      width: 100%
      height: 100%
      object-fit: cover

  .text
    display: flex
    flex: 1
    flex-direction: column
    gap: 2px
    min-width: 0

  .prompt
    display: -webkit-box
    overflow: hidden
    overflow-wrap: anywhere
    -webkit-box-orient: vertical
    -webkit-line-clamp: 2
    line-clamp: 2

  .about
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .negative
    overflow-wrap: anywhere
    font-size: var(--fs-sm)

  .actions
    display: flex
    flex-shrink: 0

  .more
    align-self: center

  .error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .state-line
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin: var(--sp-3) 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
</style>
