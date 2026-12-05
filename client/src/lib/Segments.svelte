<script lang="ts" generics="T extends string">
  // Choices side by side in one frame (DESIGN.md, 操作部品): the tabs of what is shown, or one
  // of a few. The one in use alone takes Tab; ← → Home End choose the one moved to and put the
  // keys on it.
  let {
    kind,
    label,
    options,
    value,
    onchoose,
    disabled = false,
    controls,
    name,
  }: {
    /** Tabs of a panel, or one choice of a few. */
    kind: "tabs" | "radio";
    /** What is chosen among, for those who do not see the frame. */
    label: string;
    options: readonly { value: T; label: string; title?: string }[];
    value: T;
    onchoose: (value: T) => void;
    disabled?: boolean;
    /** The panel the tabs show; each tab is `tab-<value>` for it to be named by. */
    controls?: string;
    /** What tells the frame from another on the page. */
    name?: string;
  } = $props();

  function onkeydown(event: KeyboardEvent) {
    const at = options.findIndex((one) => one.value === value);
    const to =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? (at + 1) % options.length
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? (at - 1 + options.length) % options.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? options.length - 1
              : null;
    if (to === null) {
      return;
    }
    event.preventDefault();
    onchoose(options[to].value);
    const row = (event.currentTarget as HTMLElement).parentElement;
    row?.querySelectorAll<HTMLElement>("button")[to]?.focus();
  }
</script>

<div
  class="segments {name ?? ''}"
  role={kind === "tabs" ? "tablist" : "radiogroup"}
  aria-label={label}
>
  {#each options as one (one.value)}
    <button
      type="button"
      role={kind === "tabs" ? "tab" : "radio"}
      id={kind === "tabs" ? `tab-${one.value}` : undefined}
      aria-selected={kind === "tabs" ? value === one.value : undefined}
      aria-checked={kind === "radio" ? value === one.value : undefined}
      aria-controls={controls}
      title={one.title}
      tabindex={value === one.value ? 0 : -1}
      {disabled}
      onclick={() => onchoose(one.value)}
      {onkeydown}>{one.label}</button
    >
  {/each}
</div>
