<script lang="ts">
  import type { Recipe } from "./api";
  import { models } from "./models.svelte";

  let { recipe, seed }: { recipe: Recipe; seed: number } = $props();

  const model = $derived(
    models.list.find((one) => one.id === recipe.model)?.name ?? recipe.model,
  );
  const settings = $derived(recipe.settings);
</script>

<dl class="recipe">
  <dt>seed</dt>
  <dd class="seed">{seed}</dd>
  <dt>モデル</dt>
  <dd>{model}</dd>
  <dt>サイズ</dt>
  <dd>{settings.width}×{settings.height}</dd>
  <dt>設定</dt>
  <dd>
    {settings.steps} step · CFG {settings.cfg} · {settings.sampler} / {settings.scheduler}
  </dd>
  <dt>下書き</dt>
  <dd>前半 {Math.round(recipe.gacha.cut * 100)}% で打ち切り</dd>
  <dt>プロンプト</dt>
  <dd class="prompt">{recipe.positive}</dd>
  {#if recipe.negative.trim() !== ""}
    <dt>ネガティブ</dt>
    <dd class="prompt">{recipe.negative}</dd>
  {/if}
</dl>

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
</style>
