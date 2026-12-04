<script lang="ts">
  // What the model chosen is sent, as the server reads the prompts (`POST /api/prompts/preview`):
  // the items it read as tags apart from the text sent as written, and whether it reads weights.
  import { previewPrompts, type Preview, type PromptItem } from "./api";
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
  let asked = 0;

  $effect(() => {
    const asking = { model, positive, negative };
    if (asking.model === null || asking.positive.trim() === "") {
      asked += 1;
      preview = null;
      return;
    }
    asked += 1;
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

{#if preview !== null}
  <section class="sent" aria-label="送る文" data-family={preview.family}>
    <p class="head">
      <span class="title">送る文</span>
      <span class="muted">
        {familyLabel(preview.family)}・{preview.weights
          ? "重みを読む"
          : "重みは使わない"}
      </span>
      {#if [...preview.positive.items, ...preview.negative.items].some((item) => item.kind === "tag")}
        <span class="legend muted"
          ><span class="tag">下線</span>はタグとして読んだ語</span
        >
      {/if}
    </p>
    {#each [{ name: null, read: preview.positive }, { name: "ネガティブ", read: preview.negative }] as prompt (prompt.name ?? "positive")}
      {#if prompt.read.sent !== ""}
        <p
          class="line"
          data-prompt={prompt.name === null ? "positive" : "negative"}
        >
          {#if prompt.name !== null}<span class="which muted"
              >{prompt.name}</span
            >{/if}
          {#each told(prompt.read.sent, prompt.read.items) as piece, index (index)}<span
              class={piece.item?.kind ?? "whole"}
              title={piece.item?.kind === "tag" ? title(piece.item) : undefined}
              >{piece.text}</span
            >{#if piece.after === "\n"}<br />{:else}{piece.after}{/if}{/each}
        </p>
        {#if prompt.read.weights_left_out}
          <p class="note">
            このモデルは重みを読まないため、重みを外して送ります
          </p>
        {/if}
      {/if}
    {/each}
  </section>
{/if}

<style lang="sass">
  // what is sent, small and out of the way: the pictures are what the page is for
  .sent
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    max-height: 10.5em
    padding: var(--sp-2) var(--sp-3)
    overflow-y: auto
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    font-size: var(--fs-sm)
    line-height: 1.5

  .head
    display: flex
    flex-wrap: wrap
    align-items: baseline
    gap: 0 var(--sp-2)
    margin: 0

  .title
    font-weight: 500

  .legend
    margin-left: auto
    font-size: var(--fs-xs)

  .muted
    color: var(--c-muted)

  .line
    margin: 0
    overflow-wrap: anywhere

  .which
    margin-right: var(--sp-2)
    font-size: var(--fs-xs)

  // a tag read from the dictionary is underlined; text is sent as it was written
  .tag
    text-decoration: underline dotted var(--c-accent)
    text-decoration-thickness: 1.5px
    text-underline-offset: 3px

  .text
    color: var(--c-muted)

  .note
    margin: 0
    color: var(--c-accent)
    font-size: var(--fs-xs)
</style>
