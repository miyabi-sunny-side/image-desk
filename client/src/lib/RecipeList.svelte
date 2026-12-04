<script lang="ts">
  // How a picture was made: a gacha's recipe, an edit's with the pictures it was made from, or
  // the name and size of a picture brought.
  import { finalSmall, type Final, type Recipe } from "./api";
  import { models } from "./models.svelte";
  import { sizeOf } from "./shelf";

  let {
    recipe,
    seed,
    final,
  }: { recipe: Recipe | null; seed: number; final?: Final } = $props();

  const model = $derived(
    recipe === null
      ? ""
      : (models.list.find((one) => one.id === recipe.model)?.name ??
          recipe.model),
  );
</script>

{#if recipe === null}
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
              <span class="number">{index + 1}</span>
              <img
                src={finalSmall(input)}
                alt="入力 {index + 1}"
                loading="lazy"
              />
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
    {#if recipe.gacha !== null}
      <dt>下書き</dt>
      <dd>前半 {Math.round(recipe.gacha.cut * 100)}% で打ち切り</dd>
    {/if}
    {#if recipe.strength !== undefined}
      <dt>描き直し</dt>
      <dd>強さ {recipe.strength}</dd>
    {/if}
    <dt>{recipe.gacha === null ? "指示" : "プロンプト"}</dt>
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
    font-variant-numeric: tabular-nums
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
      background: var(--c-wash-base)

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
</style>
