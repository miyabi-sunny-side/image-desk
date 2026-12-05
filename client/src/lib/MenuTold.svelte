<script lang="ts">
  // What came of what the menu of a picture did, told above the pictures it opened among: why
  // the lists could not be changed, and what a tool, a template or a character was asked.
  import { applying } from "./applying.svelte";
  import { bundling } from "./bundling.svelte";
  import { feed } from "./feed.svelte";
  import { working } from "./working.svelte";
</script>

{#if feed.failure !== null}
  <p class="msg error" role="alert">できませんでした: {feed.failure}</p>
{/if}
{#each [applying.told, working.told, bundling.told] as said, index (index)}
  {#if said?.from === "menu"}
    <p
      class="msg {said.failed ? 'error' : 'told'}"
      role={said.failed ? "alert" : "status"}
    >
      {said.text}
    </p>
  {/if}
{/each}
