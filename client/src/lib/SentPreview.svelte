<script lang="ts">
  // What the model chosen is sent, as the server reads the prompts (`POST /api/prompts/preview`):
  // the items it read as tags apart from the text sent as written, and whether it reads weights.
  // The box keeps its height whatever is written, so that what lies below does not move: three
  // lines, the rest cut, the whole shown by its button.
  import { tick } from "svelte";

  import { previewPrompts, type Preview, type PromptItem } from "./api";
  import Icon from "./Icon.svelte";
  import { familyLabel } from "./models.svelte";
  import { pieces } from "./prompting";

  let {
    model,
    positive,
    negative,
  }: { model: string | null; positive: string; negative: string } = $props();

  /** How long typing rests before the server is asked again, in milliseconds. */
  const REST = 150;

  let preview = $state<Preview | null>(null);
  let whole = $state(false);
  let cut = $state(false);
  let body = $state<HTMLElement | null>(null);
  let asked = 0;

  $effect(() => {
    const asking = { model, positive, negative };
    asked += 1;
    if (
      asking.model === null ||
      (asking.positive.trim() === "" && asking.negative.trim() === "")
    ) {
      preview = null;
      return;
    }
    const turn = asked;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      previewPrompts(
        { model: asking.model as string, positive, negative },
        controller.signal,
      )
        .then((read) => {
          // an answer to what was written before is let go
          if (turn === asked) {
            preview = read;
          }
        })
        .catch(() => {
          // what was shown stands; the next change asks again
        });
    }, REST);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  });

  /** Tells whether the three lines leave some of it out. */
  function measure() {
    // the box may be gone by the time it is measured
    cut = !whole && body !== null && body.scrollHeight > body.clientHeight + 1;
  }

  $effect(() => {
    void preview;
    void whole;
    void tick().then(measure);
  });

  const lines = $derived(
    preview === null
      ? []
      : [
          { name: null, read: preview.positive },
          { name: "ネガティブ", read: preview.negative },
        ].filter((line) => line.read.sent !== ""),
  );

  const tags = $derived(
    lines.some((line) => line.read.items.some((item) => item.kind === "tag")),
  );

  /** The model's family and what becomes of the weights, said once. */
  const about = $derived.by(() => {
    if (preview === null) {
      return "";
    }
    const family = familyLabel(preview.family);
    if (preview.weights) {
      return `${family}・重みを読む`;
    }
    const leftOut =
      preview.positive.weights_left_out || preview.negative.weights_left_out;
    return `${family}・${leftOut ? "重みは外して送る" : "重みは読まない"}`;
  });

  /** The items of `sent` with the text each is sent as, or the whole of it as one. */
  function told(sent: string, items: PromptItem[]) {
    const cut = pieces(sent, items);
    return cut === null
      ? [{ text: sent, item: null, after: "" }]
      : cut.map((text, index) => ({
          text,
          item: items[index],
          after:
            index === cut.length - 1 ? "" : items[index].break ? "\n" : ", ",
        }));
  }

  /** What a tag piece tells of itself: its name, and its weight rounded. */
  function title(item: PromptItem): string {
    const weight = Math.round(item.weight * 100) / 100;
    return `${item.name ?? item.text}${weight === 1 ? "" : ` ×${weight}`}`;
  }
</script>

<svelte:window onresize={measure} />

<section class="sent" aria-label="送る文" data-family={preview?.family}>
  <div class="head">
    <span class="title">送る文</span>
    <span class="about" title={about}>{about}</span>
    {#if tags}
      <span class="legend"><span class="tag">下線</span>＝タグ</span>
    {/if}
    <button
      class="icon-btn"
      type="button"
      aria-expanded={whole}
      aria-controls="sent-body"
      aria-label={whole ? "送る文をたたむ" : "送る文の全体を見る"}
      title={whole ? "送る文をたたむ" : "送る文の全体を見る"}
      onclick={() => (whole = !whole)}
    >
      <Icon name={whole ? "chevron-up" : "chevron-down"} />
    </button>
  </div>
  <div class="body" id="sent-body" class:whole class:cut bind:this={body}>
    {#if lines.length === 0}
      <p class="empty">
        プロンプトを書くと、選んだモデルへ送る文がここに出ます
      </p>
    {/if}
    {#each lines as line (line.name ?? "positive")}
      <p
        class="line"
        data-prompt={line.name === null ? "positive" : "negative"}
      >
        {#if line.name !== null}<span class="which">{line.name}</span>{/if}
        {#each told(line.read.sent, line.read.items) as piece, index (index)}<span
            class={piece.item?.kind ?? "whole"}
            title={piece.item?.kind === "tag" ? title(piece.item) : undefined}
            >{piece.text}</span
          >{#if piece.after === "\n"}<br />{:else}{piece.after}{/if}{/each}
      </p>
    {/each}
  </div>
</section>

<style lang="sass">
  // what is sent, small and out of the way: the pictures are what the page is for
  .sent
    padding: 0 var(--sp-1) var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    font-size: var(--fs-sm)
    line-height: 1.5

  .head
    display: flex
    align-items: center
    gap: var(--sp-2)
    height: 36px
    white-space: nowrap

  .title
    flex-shrink: 0
    font-weight: 500

  .about
    flex: 1
    min-width: 0
    overflow: hidden
    text-overflow: ellipsis
    color: var(--c-muted)

  .legend
    flex-shrink: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)

  // three lines whatever is written; the whole on asking
  .body
    height: 4.5em
    padding-right: var(--sp-2)
    overflow: hidden

    &.whole
      height: auto
      max-height: 50dvh
      overflow-y: auto

    &.cut
      mask-image: linear-gradient(to bottom, #000 66%, transparent)

  .empty
    margin: 0
    color: var(--c-muted)

  .line
    margin: 0
    overflow-wrap: anywhere

  .which
    margin-right: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-xs)

  // a tag read from the dictionary is underlined; text is sent as it was written
  .tag
    text-decoration: underline dotted var(--c-accent)
    text-decoration-thickness: 1.5px
    text-underline-offset: 3px

  .text
    color: var(--c-muted)
</style>
