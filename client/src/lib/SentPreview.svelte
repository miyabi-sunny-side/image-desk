<script lang="ts">
  // What the model chosen is sent, as the server reads the prompts (`POST /api/prompts/preview`):
  // the items it read as tags apart from the text sent as written, and whether it reads weights.
  // The box keeps its height whatever is written, so that what lies below does not move: a
  // line, the rest cut, the whole shown by its button.
  import { tick } from "svelte";

  import {
    previewPrompts,
    type LoraProblem,
    type Preview,
    type PromptItem,
  } from "./api";
  import Icon from "./Icon.svelte";
  import { dictionary } from "./dictionary.svelte";
  import { familyLabel } from "./models.svelte";
  import { go } from "./router.svelte";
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

  /** The LoRAs the prompts name: drawn with, not sent as text. */
  const named = $derived(
    preview === null
      ? []
      : [...preview.positive.items, ...preview.negative.items].filter(
          (item) => item.kind === "lora",
        ),
  );

  /** Why a LoRA cannot be drawn with, in a word. */
  const PROBLEMS: Record<LoraProblem, string> = {
    missing: "未導入",
    not_ready: "未取得",
    undecided: "系統が未定",
    other_family: "別の系統",
    strength: "強度が−5〜5の外",
  };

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
  function told(sent: string, all: PromptItem[]) {
    // a LoRA is not sent as text
    const items = all.filter((item) => item.kind !== "lora");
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
    {#if named.length > 0}
      <p class="line loras" data-loras>
        <span class="which">LoRA</span>
        {#each named as lora, index (index)}<span
            class="lora"
            data-problem={lora.problem}
            >{lora.name}{lora.strength === undefined
              ? ""
              : ` ${Math.round(lora.strength * 100) / 100}`}{#if lora.problem !== undefined}<span
                class="problem">（使えない: {PROBLEMS[lora.problem]}）</span
              >{/if}</span
          >{index < named.length - 1 ? ", " : ""}{/each}
      </p>
    {/if}
    {#if lines.length === 0 && named.length === 0}
      <p class="empty">
        {#if dictionary.state === "ready" && dictionary.status?.installed === null}
          <!-- told while nothing is written, in the place of what is sent: it takes no height of its own -->
          タグの補完は辞典を取得すると使えます。<a
            href="/settings"
            onclick={(event) => {
              event.preventDefault();
              go("settings");
            }}>設定を開く</a
          >
        {:else}
          プロンプトを書くと、選んだモデルへ送る文がここに出ます
        {/if}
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
    height: 28px
    white-space: nowrap

    .icon-btn
      width: 28px
      height: 28px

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

  // a line whatever is written, so that the draw button stays in a low window; the whole on
  // asking
  .body
    height: 1.5em
    padding-right: var(--sp-2)
    overflow: hidden

    &.whole
      height: auto
      max-height: 50dvh
      overflow-y: auto

    &.cut
      mask-image: linear-gradient(to right, #000 85%, transparent)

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

  // a LoRA is drawn with, not sent: told apart, and why one cannot be
  .lora
    font-weight: 500

  .problem
    color: var(--c-danger)
    font-weight: 400
</style>
