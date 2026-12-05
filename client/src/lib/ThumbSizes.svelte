<script lang="ts">
  // How large the pictures of the lists are shown: chosen in any row of controls above them,
  // for all of them.
  import Segments from "./Segments.svelte";
  import { THUMB_SIZES, thumbs, type ThumbSize } from "./thumbs.svelte";

  let { disabled = false }: { disabled?: boolean } = $props();

  const NAMES: Record<ThumbSize, string> = {
    s: "小さく",
    m: "中くらいに",
    l: "大きく",
  };
  const options = THUMB_SIZES.map((size) => ({
    value: size,
    label: size.toUpperCase(),
    title: NAMES[size],
  }));
</script>

<Segments
  kind="radio"
  name="sizes"
  label="絵の大きさ"
  {options}
  value={thumbs.size}
  onchoose={(size) => thumbs.choose(size)}
  {disabled}
/>
