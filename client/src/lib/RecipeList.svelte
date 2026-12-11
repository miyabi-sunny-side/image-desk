<script lang="ts">
  // How a picture was made: a gacha's recipe, an edit's with the pictures it was made from, the
  // work of a tool on its picture, or the name and size of a picture brought. The pictures it was
  // made from open on asking.
  import { controlImageUrl, finalSmall, type Final, type Recipe } from "./api";
  import { CONTROLNET_TYPE_LABELS } from "./ControlNetPanel.svelte";
  import { models } from "./models.svelte";
  import { sizeOf } from "./shelf";
  import { WORKS } from "./tools";

  let {
    recipe,
    seed,
    final,
    onopen,
  }: {
    recipe: Recipe | null;
    seed: number;
    final?: Final;
    /** Opens a picture it was made from. */
    onopen?: (id: number) => void;
  } = $props();

  const model = $derived(
    recipe === null
      ? ""
      : recipe.tool !== undefined
        ? (models.tools.find((one) => one.id === recipe.model)?.name ??
          recipe.model)
        : (models.list.find((one) => one.id === recipe.model)?.name ??
          recipe.model),
  );

  function controlnetName(id: string): string {
    return models.controlnets.find((one) => one.id === id)?.name ?? id;
  }
</script>

{#snippet source(input: number, label: string, number: number | null)}
  {#if onopen === undefined}
    <img src={finalSmall(input)} alt={label} loading="lazy" class="checker" />
  {:else}
    <button
      type="button"
      class="source"
      aria-label="{label}を開く"
      title="{label}を開く"
      onclick={() => onopen?.(input)}
    >
      <img src={finalSmall(input)} alt="" loading="lazy" class="checker" />
    </button>
  {/if}
  {#if number !== null}<span class="number">{number}</span>{/if}
{/snippet}

{#if recipe !== null && recipe.tool !== undefined}
  <!-- the work of a tool: what it did, by which tool, to which picture; no prompt, no steps -->
  <dl class="recipe">
    <dt>作業</dt>
    <dd>{WORKS[recipe.tool].made}</dd>
    <dt>道具</dt>
    <dd>{model}</dd>
    {#if recipe.inputs !== undefined && recipe.inputs.length > 0}
      <dt>元の絵</dt>
      <dd>
        <ol class="inputs" aria-label="元の絵">
          <li>{@render source(recipe.inputs[0], "元の絵", null)}</li>
        </ol>
      </dd>
    {/if}
    <dt>サイズ</dt>
    <dd>
      {final === undefined
        ? recipe.settings.width
        : sizeOf(final).width}×{final === undefined
        ? recipe.settings.height
        : sizeOf(final).height}
    </dd>
  </dl>
{:else if recipe === null}
  <dl class="recipe">
    <dt>取り込み</dt>
    <dd>{final?.name ?? "名前なし"}</dd>
    {#if final !== undefined}
      <dt>サイズ</dt>
      <dd>{sizeOf(final).width}×{sizeOf(final).height}</dd>
    {/if}
  </dl>
{:else}
  {@const settings = recipe.settings}
  <dl class="recipe">
    {#if recipe.inputs !== undefined && recipe.inputs.length > 0}
      <dt>入力</dt>
      <dd>
        <ol class="inputs" aria-label="元にした絵">
          {#each recipe.inputs as input, index (index)}
            <li>
              {@render source(input, `入力 ${index + 1}`, index + 1)}
            </li>
          {/each}
        </ol>
      </dd>
    {/if}
    <dt>seed</dt>
    <dd class="seed">{seed}</dd>
    <dt>モデル</dt>
    <dd>{model}</dd>
    <dt>サイズ</dt>
    <dd>
      {final === undefined ? settings.width : sizeOf(final).width}×{final ===
      undefined
        ? settings.height
        : sizeOf(final).height}
    </dd>
    <dt>設定</dt>
    <dd>
      {settings.steps} step · CFG {settings.cfg} · {settings.sampler} / {settings.scheduler}
    </dd>
    {#if recipe.edit_options !== undefined && (recipe.edit_options.magic_prompt === false || recipe.edit_options.snapback === false)}
      <dt>詳細</dt>
      <dd>
        {[
          ...(recipe.edit_options.magic_prompt === false
            ? ["Magic Prompt オフ"]
            : []),
          ...(recipe.edit_options.snapback === false ? ["Snapback オフ"] : []),
        ].join(" · ")}
      </dd>
    {/if}
    {#if recipe.gacha !== null}
      <dt>下書き</dt>
      <dd>前半 {Math.round(recipe.gacha.cut * 100)}% で打ち切り</dd>
    {/if}
    {#if recipe.strength !== undefined}
      {#if recipe.masked === false}
        <dt>差分 (img2img)</dt>
        <dd>変化の強さ {recipe.strength}</dd>
      {:else}
        <dt>描き直し</dt>
        <dd>強さ {recipe.strength}</dd>
      {/if}
    {/if}
    {#if recipe.controlnets !== undefined && recipe.controlnets.length > 0}
      <dt>ControlNet</dt>
      <dd>
        <ul class="controlnets" aria-label="使用した ControlNet">
          {#each recipe.controlnets as slot, index (index)}
            <li>
              <img
                class="cn-thumb"
                src={controlImageUrl(slot.image_id)}
                alt={`制御画像 #${slot.image_id}`}
                loading="lazy"
              />
              <span class="cn-detail">
                {controlnetName(slot.controlnet)}（{CONTROLNET_TYPE_LABELS[
                  slot.mode
                ] ?? slot.mode}）· 強度 {slot.strength} · {slot.start_percent}〜{slot.end_percent}
              </span>
            </li>
          {/each}
        </ul>
      </dd>
    {/if}
    <dt>
      {recipe.gacha === null && recipe.masked !== false ? "指示" : "プロンプト"}
    </dt>
    <dd class="prompt">{recipe.positive}</dd>
    {#if recipe.negative.trim() !== ""}
      <dt>ネガティブ</dt>
      <dd class="prompt">{recipe.negative}</dd>
    {/if}
  </dl>
{/if}

<style lang="sass">
  .recipe
    display: grid
    grid-template-columns: auto minmax(0, 1fr)
    gap: var(--sp-1) var(--sp-3)
    margin: 0
    font-size: var(--fs-sm)
    line-height: 1.5

  dt
    color: var(--c-muted)

  dd
    margin: 0
    overflow-wrap: anywhere

  .seed
    user-select: all

  .prompt
    white-space: pre-wrap

  // the pictures an edit was made from, small, each with the number the instruction names it by
  .inputs
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

    li
      position: relative

    img
      display: block
      width: 64px
      height: 64px
      object-fit: cover
      border-radius: var(--radius-sm)

  // a picture it was made from, pressed to open it
  .source
    display: block
    padding: 0
    border: none
    border-radius: var(--radius-sm)
    background: none
    cursor: pointer

    &:hover img
      outline: 1px solid var(--c-muted)

  .number
    position: absolute
    top: 2px
    left: 2px
    min-width: 18px
    padding: 0 4px
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600
    text-align: center

  .controlnets
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    margin: 0
    padding: 0
    list-style: none

    li
      display: flex
      align-items: center
      gap: var(--sp-2)

  .cn-thumb
    width: 32px
    height: 32px
    flex: 0 0 32px
    object-fit: cover
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-wash-base)

  .cn-detail
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
</style>
