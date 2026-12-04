<script lang="ts">
  // A picture of the shelf drawn again where a mask paints: the mask painted over the picture
  // with a brush and an eraser, in the picture's own pixels however small it is shown, each
  // hand undone whole; sent with its edges blurred inward, with what is drawn there, by a model
  // of SDXL. The mask stays while the dialog does, to ask again on other terms
  // (DESIGN.md, 一部を描き直す).
  import { askInpaint, finalPicture, type Final } from "./api";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import {
    coverage,
    feathered,
    featherOf,
    maskPng,
    rasterized,
    redone,
    stroked,
    undone,
    type Hands,
    type Point,
    type Stroke,
  } from "./mask";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import PromptField from "./PromptField.svelte";
  import { sizeOf } from "./shelf";
  import { untrack } from "svelte";

  let { picture, onclose }: { picture: Final; onclose: () => void } = $props();

  const size = untrack(() => sizeOf(picture));
  const short = Math.min(size.width, size.height);
  /** The brush's radius, in the picture's pixels: from a hair to a tenth of the shorter side. */
  const LEAST = Math.max(1, Math.round(short * 0.004));
  const MOST = Math.max(LEAST + 1, Math.round(short * 0.1));

  let canvas = $state<HTMLCanvasElement | undefined>();
  let hands = $state<Hands>({ done: [], undone: [] });
  /** The hand painting now, and where it was last. */
  let current: Stroke | null = null;
  let mode = $state<"paint" | "erase">("paint");
  let brush = $state(Math.round(short * 0.03));
  let shown = $state(true);
  let feather = $state(featherOf(size.width, size.height));
  let prompt = $state("");
  const sdxl = $derived(
    models.list.filter((model) => model.family === "sdxl" && model.available),
  );
  let model = $state<string | null>(null);
  const chosen = $derived(
    sdxl.find((one) => one.id === model)?.id ?? sdxl[0]?.id ?? null,
  );
  let strength = $state(0.75);
  let count = $state(2);
  let seed = $state<number | null>(null);
  let sending = $state(false);
  let failed = $state<string | null>(null);
  let asked = $state<string | null>(null);

  /** Why nothing can be drawn again here, if it cannot. */
  const unable = $derived(
    !models.inpaint
      ? "描き直しには、ComfyUIにcustom nodeのComfyUI-Inpaint-CropAndStitch（commit 6005efc0）を入れる必要があります。"
      : sdxl.length === 0
        ? "描き直しに使えるSDXLのモデルがありません。"
        : null,
  );

  /** Where `event` is on the picture, in its own pixels. */
  function pointOf(event: PointerEvent): Point {
    const box = (canvas as HTMLCanvasElement).getBoundingClientRect();
    return {
      x: ((event.clientX - box.left) * size.width) / box.width,
      y: ((event.clientY - box.top) * size.height) / box.height,
    };
  }

  function line(stroke: Stroke, from: Point, to: Point) {
    const context = canvas?.getContext("2d");
    if (context === null || context === undefined || stroke.kind === "clear") {
      return;
    }
    context.globalCompositeOperation =
      stroke.kind === "erase" ? "destination-out" : "source-over";
    context.strokeStyle = "#ff4040";
    context.lineWidth = stroke.radius * 2;
    context.lineCap = "round";
    context.lineJoin = "round";
    context.beginPath();
    context.moveTo(from.x, from.y);
    context.lineTo(to.x, to.y);
    context.stroke();
  }

  /** Draws what the hands painted anew, after an undo, a redo or a clear. */
  function redraw() {
    const context = canvas?.getContext("2d");
    if (context === null || context === undefined) {
      return;
    }
    context.clearRect(0, 0, size.width, size.height);
    for (const stroke of hands.done) {
      if (stroke.kind === "clear") {
        context.clearRect(0, 0, size.width, size.height);
        continue;
      }
      stroke.points.forEach((point, at) =>
        line(stroke, stroke.points[Math.max(at - 1, 0)], point),
      );
    }
  }

  $effect(() => {
    void hands;
    void canvas;
    redraw();
  });

  function onpointerdown(event: PointerEvent) {
    if (event.pointerType === "mouse" && event.button !== 0) {
      return;
    }
    event.preventDefault();
    canvas?.setPointerCapture?.(event.pointerId);
    const at = pointOf(event);
    current = { kind: mode, radius: brush, points: [at] };
    line(current, at, at);
  }

  function onpointermove(event: PointerEvent) {
    if (current === null || current.kind === "clear") {
      return;
    }
    // every point the pointer passed, also those between two events of a fast hand
    const passed = event.getCoalescedEvents?.() ?? [event];
    for (const one of passed.length > 0 ? passed : [event]) {
      const at = pointOf(one);
      const last = current.points[current.points.length - 1];
      current.points.push(at);
      line(current, last, at);
    }
  }

  function onpointerup() {
    if (current !== null) {
      hands = stroked(hands, current);
      current = null;
    }
  }

  function undo() {
    hands = undone(hands);
  }

  function redo() {
    hands = redone(hands);
  }

  function clear() {
    if (hands.done.length > 0) {
      hands = stroked(hands, { kind: "clear" });
    }
  }

  async function submit() {
    if (sending || unable !== null || chosen === null) {
      return;
    }
    failed = null;
    asked = null;
    const mask = rasterized(hands.done, size.width, size.height);
    const painted = coverage(mask);
    if (painted === "none") {
      failed = "塗った所がありません。描き直す所を塗ってください";
      return;
    }
    if (painted === "all") {
      failed =
        "絵の全部を塗ると描き直せません。全体を変えるなら加工を使ってください";
      return;
    }
    if (prompt.trim() === "") {
      failed = "描くものを入力してください";
      return;
    }
    sending = true;
    try {
      const url = maskPng(
        feathered(mask, size.width, size.height, feather),
        size.width,
        size.height,
      );
      await askInpaint({
        picture: picture.id,
        mask: url,
        model: chosen,
        positive: prompt,
        strength,
        count,
        ...(seed === null ? {} : { seed }),
      });
      asked = `頼みました（${count}枚）。結果は棚に並びます。塗った所はそのままなので、条件を変えてもう一度頼めます`;
      void feed.refresh();
    } catch (error) {
      failed = `頼めませんでした: ${error instanceof Error ? error.message : String(error)}`;
    } finally {
      sending = false;
    }
  }

  /** The keys of the dialog: the brush, the hands and the asking; a field keeps its own. */
  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing || event.defaultPrevented) {
      return;
    }
    const target = event.target as HTMLElement | null;
    const typing = target?.closest("input[type=text], textarea") != null;
    const control = event.ctrlKey || event.metaKey;
    if (control && event.key === "Enter") {
      event.preventDefault();
      void submit();
      return;
    }
    if (typing) {
      return;
    }
    const key = event.key.toLowerCase();
    const handled = (() => {
      if (control && key === "z") {
        if (event.shiftKey) {
          redo();
        } else {
          undo();
        }
        return true;
      }
      if (control && key === "y") {
        redo();
        return true;
      }
      if (control || event.altKey) {
        return false;
      }
      switch (event.key) {
        case "[":
          brush = Math.max(LEAST, Math.round(brush / 1.25));
          return true;
        case "]":
          brush = Math.min(MOST, Math.round(brush * 1.25) + 1);
          return true;
        case "e":
          mode = mode === "erase" ? "paint" : "erase";
          return true;
        case "v":
          shown = !shown;
          return true;
        default:
          return false;
      }
    })();
    if (handled) {
      event.preventDefault();
    }
  }
</script>

<Modal title="一部を描き直す" size="full" {onclose}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="inpaint" {onkeydown}>
    <div class="stage" style:--ratio="{size.width} / {size.height}">
      <img src={finalPicture(picture.id)} alt="描き直す絵" />
      <canvas
        width={size.width}
        height={size.height}
        class:hidden={!shown}
        aria-label="塗る面"
        bind:this={canvas}
        {onpointerdown}
        {onpointermove}
        {onpointerup}
        onpointercancel={onpointerup}
      ></canvas>
    </div>
    <div class="controls">
      <div class="tools" role="group" aria-label="塗る道具">
        <button
          type="button"
          class="tool"
          aria-pressed={mode === "paint"}
          onclick={() => (mode = "paint")}>筆</button
        >
        <button
          type="button"
          class="tool"
          aria-pressed={mode === "erase"}
          onclick={() => (mode = "erase")}>消しゴム</button
        >
        <button
          class="icon-btn"
          type="button"
          aria-label="取り消し"
          title="取り消し（Ctrl+Z）"
          disabled={hands.done.length === 0}
          onclick={undo}
        >
          <Icon name="undo-2" />
        </button>
        <button
          type="button"
          class="tool"
          disabled={hands.undone.length === 0}
          onclick={redo}>やり直し</button
        >
        <button
          type="button"
          class="tool"
          disabled={hands.done.length === 0}
          onclick={clear}>全部消す</button
        >
        <button
          type="button"
          class="tool"
          aria-pressed={!shown}
          onclick={() => (shown = !shown)}>塗りを隠す</button
        >
      </div>
      <label class="range">
        <span>筆の太さ <span class="value">{brush * 2}px</span></span>
        <input
          type="range"
          min={LEAST}
          max={MOST}
          step="1"
          bind:value={brush}
        />
      </label>
      <label class="range">
        <span>縁のぼかし <span class="value">{feather}px</span></span>
        <input
          type="range"
          min="0"
          max={Math.round(short * 0.05)}
          step="1"
          bind:value={feather}
        />
      </label>
      <PromptField
        id="inpaint-prompt"
        label="描くもの"
        rows={2}
        bind:value={prompt}
        model={chosen}
      />
      <label class="field">
        <span class="label">モデル（SDXL）</span>
        <select
          value={chosen ?? ""}
          disabled={sdxl.length === 0}
          onchange={(event) => (model = event.currentTarget.value)}
        >
          {#if chosen === null}
            <option value="" disabled>使えるモデルがありません</option>
          {/if}
          {#each sdxl as one (one.id)}
            <option value={one.id}>{one.name}</option>
          {/each}
        </select>
      </label>
      <label class="range">
        <span>描き直しの強さ <span class="value">{strength}</span></span>
        <input
          type="range"
          min="0.05"
          max="1"
          step="0.05"
          bind:value={strength}
        />
      </label>
      <div class="more">
        <label class="field">
          <span class="label">枚数</span>
          <input type="number" min="1" max="16" bind:value={count} />
        </label>
        <label class="field">
          <span class="label">seed</span>
          <input type="number" placeholder="自動" bind:value={seed} />
        </label>
      </div>
      {#if unable !== null}
        <p class="muted" role="status">{unable}</p>
      {/if}
      <button
        class="btn primary"
        type="button"
        disabled={unable !== null || sending}
        aria-busy={sending}
        onclick={() => void submit()}
      >
        {#if sending}<span class="spinner" aria-hidden="true"
          ></span>{/if}描き直す
      </button>
      {#if failed !== null}
        <p class="error" role="alert">{failed}</p>
      {/if}
      {#if asked !== null}
        <p class="done" role="status">{asked}</p>
      {/if}
    </div>
  </div>
</Modal>

<style lang="sass">
  .inpaint
    display: grid
    gap: var(--sp-4)

    @media (min-width: 1024px)
      grid-template-columns: minmax(0, 1fr) 320px
      align-items: start

  // the picture whole within the dialog, the mask over it at the same place
  .stage
    position: relative
    width: min(100%, calc(70dvh * var(--ratio)))
    aspect-ratio: var(--ratio)
    margin: 0 auto

    img, canvas
      position: absolute
      inset: 0
      width: 100%
      height: 100%

    img
      object-fit: contain
      user-select: none
      pointer-events: none

    // painting, not the page scrolling, takes a touch
    canvas
      opacity: 0.55
      touch-action: none
      cursor: crosshair

      &.hidden
        opacity: 0

  .controls
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

  .tools
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .tool
    min-height: 36px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)
    cursor: pointer

    &[aria-pressed="true"]
      background: var(--c-accent-subtle)
      font-weight: 600

    &:disabled
      opacity: 0.5
      cursor: default

  .icon-btn:disabled
    opacity: 0.5
    cursor: default

  .range
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    font-size: var(--fs-sm)

    input
      width: 100%

  .value
    margin-left: var(--sp-1)
    color: var(--c-muted)
    font-variant-numeric: tabular-nums

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    min-width: 0

  .label
    font-size: var(--fs-md)
    font-weight: 500

  select, .field input
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit

  .more
    display: flex
    gap: var(--sp-2)

    .field
      flex: 1

  .primary
    min-height: 44px

  p
    margin: 0
    font-size: var(--fs-sm)

  .muted
    color: var(--c-muted)

  .error
    color: var(--c-danger)

  .done
    color: var(--c-on-surface)
</style>
