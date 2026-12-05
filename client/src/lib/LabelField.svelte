<script lang="ts">
  // A name of a label typed, the labels there are offered as it is (those whose name or reading
  // holds it, those that begin with it first) and a name no label has offered to be made. One
  // is chosen as they open: the label of the very name, else the first. ↓ ↑ go through them,
  // Enter takes the one chosen: a label is made only when that is the one chosen. Esc lets
  // what is typed go before anything else; an IME that composes keeps every key. What is taken
  // is handed on, and the field is let go of for the next.
  import { tick } from "svelte";

  import { album } from "./album.svelte";
  import { matching, named } from "./labeling";

  let {
    id,
    label,
    onchoose,
    busy = false,
    element = $bindable(),
  }: {
    id: string;
    label: string;
    onchoose: (name: string) => void | Promise<void>;
    busy?: boolean;
    element?: HTMLInputElement;
  } = $props();

  let typed = $state("");
  /** The choice chosen: as they open, the label of the very name typed, else the first. */
  let at = $state(-1);

  const offered = $derived(matching(album.labels, typed));
  /** Whether what is typed names a label anew. */
  const fresh = $derived(
    typed.trim() !== "" && named(album.labels, typed) === null,
  );
  const choices = $derived([
    ...offered.map((one) => ({ name: one.name, fresh: false })),
    ...(fresh ? [{ name: typed.trim(), fresh: true }] : []),
  ]);
  const open = $derived(choices.length > 0);

  /** As the choices open anew, the one of the very name typed is chosen, else the first. */
  function chooseFirst() {
    const same = named(album.labels, typed);
    const index =
      same === null ? -1 : choices.findIndex((one) => one.name === same.name);
    at = index >= 0 ? index : choices.length > 0 ? 0 : -1;
  }

  async function choose(name: string) {
    if (busy || name.trim() === "") {
      return;
    }
    typed = "";
    at = -1;
    await onchoose(name.trim());
    await tick();
    element?.focus();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229) {
      return;
    }
    if (event.key === "ArrowDown" && open) {
      event.preventDefault();
      at = Math.min(at + 1, choices.length - 1);
    } else if (event.key === "ArrowUp" && open) {
      event.preventDefault();
      at = Math.max(at - 1, 0);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (open && at >= 0) {
        void choose(choices[at].name);
      }
    } else if (event.key === "Escape" && typed !== "") {
      event.preventDefault();
      typed = "";
      at = -1;
    }
  }
</script>

<div class="field">
  <label class="label" for={id}>{label}</label>
  <input
    {id}
    type="text"
    autocomplete="off"
    role="combobox"
    aria-autocomplete="list"
    aria-expanded={open}
    aria-controls={open ? `${id}-choices` : undefined}
    aria-activedescendant={open && at >= 0 ? `${id}-choice-${at}` : undefined}
    maxlength="100"
    bind:value={typed}
    bind:this={element}
    oninput={chooseFirst}
    {onkeydown}
  />
  {#if open}
    <ul
      class="choices"
      id="{id}-choices"
      role="listbox"
      aria-label="ラベルの候補"
    >
      {#each choices as choice, index (choice.name)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="{id}-choice-{index}"
          role="option"
          aria-selected={index === at}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => void choose(choice.name)}
        >
          {#if choice.fresh}
            <span class="fresh">新しく作る</span>
          {/if}
          {choice.name}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style lang="sass">
  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .label
    font-size: var(--fs-md)
    font-weight: 500

  input
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-strong)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit

  // the labels offered under the field, as the candidates of a prompt are
  .choices
    margin: 0
    padding: var(--sp-1) 0
    list-style: none
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)

    li
      display: flex
      align-items: center
      gap: var(--sp-2)
      min-height: 36px
      padding: var(--sp-1) var(--sp-3)
      cursor: pointer

      &[aria-selected="true"]
        background: var(--c-hover-1)
        box-shadow: inset 2px 0 0 var(--c-accent)

  .fresh
    color: var(--c-accent-text)
    font-size: var(--fs-xs)
    font-weight: 600
</style>
