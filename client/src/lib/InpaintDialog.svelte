<script lang="ts">
  // A picture of the shelf drawn again where a mask paints: the mask painted over the picture
  // with a brush and an eraser, in the picture's own pixels however small it is shown, each
  // hand undone whole; sent with its edges blurred inward, with what is drawn there, by a model
  // of SDXL. The mask stays while the dialog does, to ask again on other terms.
  import { askInpaint, finalPicture, type Final } from "./api";
  import { feed } from "./feed.svelte";
  import GuidedRange from "./GuidedRange.svelte";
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
    withheld,
    type Hands,
    type Point,
    type Stroke,
  } from "./mask";
  import Modal from "./Modal.svelte";
  import { models } from "./models.svelte";
  import PromptField from "./PromptField.svelte";
  import { editable } from "./keys";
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
  let negative = $state("");
  const sdxl = $derived(
    models.list.filter((model) => model.family === "sdxl" && model.available),
  );
  let model = $state<string | null>(null);
  const chosen = $derived(
    sdxl.find((one) => one.id === model)?.id ?? sdxl[0]?.id ?? null,
  );
  const INPAINT_STRENGTH_PRESETS = [
    { label: "弱め", value: 0.5 },
    { label: "標準", value: 0.75 },
    { label: "強め", value: 0.85 },
  ] as const;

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

  /** How much of the picture the hands painted. */
  const painted = $derived(
    coverage(rasterized(hands.done, size.width, size.height)),
  );
  /** Why it cannot be asked for yet, told by the button that asks. */
  const why = $derived(unable ?? withheld(painted, prompt));

  let holder = $state<HTMLElement | undefined>();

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
    if (sending || why !== null || chosen === null) {
      return;
    }
    failed = null;
    asked = null;
    const mask = rasterized(hands.done, size.width, size.height);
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
        ...(negative.trim() === "" ? {} : { negative }),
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

  /** The keys of the dialog, wherever the keys are in it: the brush, the hands and the asking;
   * what is typed into keeps its own. */
  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing || event.defaultPrevented) {
      return;
    }
    const open = document.querySelectorAll('[aria-modal="true"]');
    if (holder == null || open[open.length - 1]?.contains(holder) !== true) {
      return;
    }
    const target = event.target instanceof Element ? event.target : null;
    const control = event.ctrlKey || event.metaKey;
    if (control && event.key === "Enter") {
      event.preventDefault();
      void submit();
      return;
    }
    if (editable(target)) {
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

<svelte:window {onkeydown} />

<Modal title="一部を描き直す" size="full" {onclose}>
  <div class="inpaint" bind:this={holder}>
    <!-- the picture as large as what is left of the dialog lets it be -->
    <div class="room">
      <div class="stage" style:--ratio={size.width / size.height}>
        <img class="checker" src={finalPicture(picture.id)} alt="描き直す絵" />
        <!-- the keys begin on it: the brush's keys work from it at once -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <canvas
          width={size.width}
          height={size.height}
          class:hidden={!shown}
          aria-label="塗る面"
          tabindex="0"
          data-autofocus
          bind:this={canvas}
          {onpointerdown}
          {onpointermove}
          {onpointerup}
          onpointercancel={onpointerup}
        ></canvas>
      </div>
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
          aria-label="元に戻す"
          title="元に戻す（Ctrl+Z）"
          disabled={hands.done.length === 0}
          onclick={undo}
        >
          <Icon name="undo-2" />
        </button>
        <button
          class="icon-btn"
          type="button"
          aria-label="やり直す"
          title="やり直す（Ctrl+Shift+Z）"
          disabled={hands.undone.length === 0}
          onclick={redo}
        >
          <Icon name="redo-2" />
        </button>
        <button
          class="icon-btn"
          type="button"
          aria-label="全部消す"
          title="全部消す"
          disabled={hands.done.length === 0}
          onclick={clear}
        >
          <Icon name="trash" />
        </button>
        <button
          class="icon-btn"
          type="button"
          aria-label="塗りを隠す"
          title="塗りを隠す（v）"
          aria-pressed={!shown}
          onclick={() => (shown = !shown)}
        >
          <Icon name="eye-off" />
        </button>
      </div>
      <label class="range inline">
        <span>筆の太さ <span class="value">{brush * 2}px</span></span>
        <input
          type="range"
          min={LEAST}
          max={MOST}
          step="1"
          aria-valuetext="{brush * 2}px"
          bind:value={brush}
        />
      </label>
      <PromptField
        id="inpaint-prompt"
        label="描くもの"
        rows={2}
        bind:value={prompt}
        model={chosen}
      />
      <details class="fold">
        <summary
          >ネガティブ{#if negative.trim() !== ""}<span class="filled"
              >入力あり</span
            >{/if}</summary
        >
        <PromptField
          id="inpaint-negative"
          label="ネガティブ"
          quiet
          rows={2}
          bind:value={negative}
          model={chosen}
        />
      </details>
      <div class="ask">
        <button
          class="btn primary"
          type="button"
          disabled={why !== null || sending}
          aria-busy={sending}
          aria-describedby={why === null ? undefined : "inpaint-why"}
          onclick={() => void submit()}
        >
          {#if sending}<span class="spinner" aria-hidden="true"
            ></span>{/if}描き直す
        </button>
        {#if why !== null}
          <p class="muted" id="inpaint-why" role="status">{why}</p>
        {/if}
        {#if failed !== null}
          <p class="error" role="alert">{failed}</p>
        {/if}
        {#if asked !== null}
          <p class="done" role="status">{asked}</p>
        {/if}
      </div>
      <details class="settings">
        <summary>モデル・強さ・枚数など</summary>
        <div class="inside">
          <label class="range">
            <span>縁のぼかし <span class="value">{feather}px</span></span>
            <input
              type="range"
              min="0"
              max={Math.round(short * 0.05)}
              step="1"
              aria-valuetext="{feather}px"
              bind:value={feather}
            />
          </label>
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
          <GuidedRange
            id="inpaint-strength"
            label="描き直しの強さ"
            value={strength}
            min={0.05}
            max={1.0}
            step={0.05}
            recMin={0.45}
            recMax={0.85}
            presets={INPAINT_STRENGTH_PRESETS}
            onchange={(next) => {
              strength = next;
            }}
          />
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
        </div>
      </details>
    </div>
  </div>
</Modal>

<style lang="sass">
  // the whole of the dialog below its head: the picture takes what the controls leave, so that
  // it is seen whole with the button that asks, in any window (Modal: 80dvh, its head and edges)
  .inpaint
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    height: calc(80dvh - 84px)
    min-height: 0

    @media (min-width: 1024px)
      display: grid
      grid-template-columns: minmax(0, 1fr) 320px
      grid-template-rows: minmax(0, 1fr)

  // where the picture is fitted: as wide and high as it is left
  .room
    flex: 1 1 0
    min-height: 120px
    container-type: size

  .stage
    position: relative
    width: min(100cqw, 100cqh * var(--ratio))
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

      // the ring of the keys within the picture's edge
      &:focus-visible
        outline-offset: -2px

  .controls
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

    @media (min-width: 1024px)
      gap: var(--sp-3)
      overflow-y: auto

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

  .range
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    font-size: var(--fs-sm)

    input
      width: 100%

    // its name and the slider on one line
    &.inline
      flex-direction: row
      align-items: center
      gap: var(--sp-2)

      > span
        flex-shrink: 0

  .value
    margin-left: var(--sp-1)
    color: var(--c-muted)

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
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  .more
    display: flex
    gap: var(--sp-2)

    .field
      flex: 1

  .ask
    display: flex
    flex-direction: column
    gap: var(--sp-1)

    // as high as the fields it sends
    .btn
      min-height: 44px

  .settings
    font-size: var(--fs-sm)

    summary
      color: var(--c-muted)
      cursor: pointer

    .inside
      display: flex
      flex-direction: column
      gap: var(--sp-3)
      padding-top: var(--sp-2)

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
