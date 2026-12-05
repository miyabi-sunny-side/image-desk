<script lang="ts">
  // The choices of a menu, as rows of its list (`.choice-list`): each by its name, with the key
  // that does the same at its end; one that cannot be done stays in its place, with why.
  import type { Choice } from "./actionMenu";

  let {
    choices,
    onchoose,
    menu = false,
  }: {
    choices: Choice[];
    /** A choice pressed that can be done. */
    onchoose: (choice: Choice) => void;
    /** Whether the list is a menu, its choices told as the items of one. */
    menu?: boolean;
  } = $props();

  function unable(choice: Choice): boolean {
    return choice.why !== null && choice.why !== undefined;
  }
</script>

{#each choices as choice (choice.mark)}
  <li class:apart={choice.apart === true} role={menu ? "none" : undefined}>
    <button
      type="button"
      role={menu ? "menuitem" : undefined}
      class:danger={choice.danger === true}
      {...{ [choice.mark]: true }}
      aria-disabled={unable(choice) ? "true" : undefined}
      aria-keyshortcuts={choice.key}
      onclick={() => {
        if (!unable(choice)) {
          onchoose(choice);
        }
      }}
    >
      {#if choice.key === undefined}
        {choice.label}
      {:else}
        <span class="keyed"
          >{choice.label}<kbd aria-hidden="true">{choice.key}</kbd></span
        >
      {/if}
      {#if unable(choice)}
        <span class="why">{choice.why}</span>
      {/if}
    </button>
  </li>
{/each}
