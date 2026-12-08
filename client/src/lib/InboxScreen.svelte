<script lang="ts">
  // The pictures other tools handed in, in the order they came: each with who sent it, what
  // they ask and where it came from; taken onto the shelf (into the album with labels, and
  // into the edit as its next picture, when asked) or thrown away.
  import { tick } from "svelte";

  import { fetchInbox, takeFromInbox, throwAway, type InboxItem } from "./api";
  import { album } from "./album.svelte";
  import ConfirmModal from "./ConfirmModal.svelte";
  import { edit } from "./edit.svelte";
  import { feed } from "./feed.svelte";
  import Icon from "./Icon.svelte";
  import LabelField from "./LabelField.svelte";
  import { loadModels } from "./models.svelte";
  import { fields } from "./fields.svelte";
  import { go } from "./router.svelte";
  import { onDate } from "./words";

  let title = $state<HTMLElement | undefined>();
  let items = $state<InboxItem[]>([]);
  let reading = $state<"loading" | "ready" | "error">("loading");
  let failed = $state<string | null>(null);
  let told = $state<string | null>(null);
  /** The picture being taken, and how. */
  let taking = $state<InboxItem | null>(null);
  let intoAlbum = $state(true);
  /** The names of the labels put on the picture taken: a name no label has is made. */
  let labels = $state<string[]>([]);
  let intoEdit = $state(false);
  let throwing = $state<InboxItem | null>(null);
  let busy = $state(false);

  async function load() {
    try {
      items = await fetchInbox();
      reading = "ready";
    } catch {
      reading = "error";
    }
  }

  $effect(() => {
    title?.focus({ preventScroll: true });
    void loadModels();
  });

  // read again as more come: the queue tells how many wait
  $effect(() => {
    void feed.inbox;
    void load();
  });

  async function focusOn(id: number | null, control: string) {
    await tick();
    (
      (id === null
        ? null
        : document.querySelector<HTMLElement>(
            `[data-item="${id}"] [${control}]`,
          )) ??
      document.querySelector<HTMLElement>("[data-item] [data-take]") ??
      document.querySelector<HTMLElement>(".inbox h1")
    )?.focus();
  }

  function begin(item: InboxItem) {
    taking = item;
    intoAlbum = true;
    labels = [];
    intoEdit = false;
    void tick().then(() =>
      document
        .querySelector<HTMLElement>(`[data-item="${item.id}"] .take input`)
        ?.focus(),
    );
  }

  /** Takes `item` onto the shelf as asked: the labels named (new ones made) put it in the
   * album, and it is the next picture of the edit when asked. */
  async function take(event: SubmitEvent, item: InboxItem) {
    event.preventDefault();
    if (busy) {
      return;
    }
    busy = true;
    failed = null;
    told = null;
    try {
      // the labels named, a name no label has made
      const ids: number[] = [];
      for (const name of labels) {
        ids.push((await album.labelNamed(name)).id);
      }
      const final = await takeFromInbox(item.id, {
        album: intoAlbum || ids.length > 0,
        ...(ids.length > 0 ? { labels: ids } : {}),
      });
      await album.load();
      taking = null;
      const index = items.findIndex((one) => one.id === item.id);
      await load();
      await feed.refresh();
      if (intoEdit) {
        edit.relay(final.id);
        go("edit");
        // the keys go on to the instruction of the edit it is a picture of
        await tick();
        fields.element("positive")?.focus();
        return;
      }
      told = `受け取りました。棚に並びます${intoAlbum || ids.length > 0 ? "（アルバムにも入れました）" : ""}`;
      await focusOn(
        items[Math.min(index, items.length - 1)]?.id ?? null,
        "data-take",
      );
    } catch (error) {
      failed = `受け取れませんでした: ${error instanceof Error ? error.message : String(error)}`;
    } finally {
      busy = false;
    }
  }

  async function discard(item: InboxItem) {
    throwing = null;
    failed = null;
    told = null;
    const index = items.findIndex((one) => one.id === item.id);
    try {
      await throwAway(item.id);
      await load();
      told = "捨てました";
    } catch (error) {
      failed = `捨てられませんでした: ${error instanceof Error ? error.message : String(error)}`;
    }
    await focusOn(
      items[Math.min(index, items.length - 1)]?.id ?? null,
      "data-take",
    );
  }
</script>

<section class="screen inbox" aria-labelledby="inbox-title">
  <div class="screen-bar">
    <h1 id="inbox-title" tabindex="-1" bind:this={title}>受信箱</h1>
  </div>
  {#if told !== null}
    <p class="msg told" role="status">{told}</p>
  {/if}
  {#if failed !== null}
    <p class="msg error" role="alert">{failed}</p>
  {/if}
  {#if reading === "loading"}
    <p class="msg">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if reading === "error"}
    <p class="msg error" role="alert">
      読み込めませんでした
      <button class="btn compact" type="button" onclick={() => void load()}
        >再試行</button
      >
    </p>
  {:else if items.length === 0}
    <p class="msg">
      預かった絵はありません。ほかの道具が絵を預けると、ここに並びます
    </p>
  {:else}
    <ul class="items">
      {#each items as item (item.id)}
        <li class="card item" data-item={item.id}>
          <a class="picture" href={item.picture} target="_blank" rel="noopener">
            <img
              class="checker"
              src={item.small}
              alt="預かった絵 {item.id}"
              loading="lazy"
            />
          </a>
          <div class="text">
            <p class="sender">{item.sender}</p>
            {#if item.note !== ""}
              <p class="note">{item.note}</p>
            {/if}
            <p class="about">
              {#if item.source !== null}<span>出どころ: {item.source}</span
                >{/if}
              {#if item.name !== null}<span>{item.name}</span>{/if}
              <span>{item.width}×{item.height}</span>
              <span>{onDate(item.received)}</span>
            </p>
            {#if taking?.id === item.id}
              <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
              <form
                class="take"
                onkeydown={(event) => {
                  // Esc, not taken by the field of the labels, calls it off
                  if (event.key === "Escape" && !event.defaultPrevented) {
                    event.preventDefault();
                    taking = null;
                    void focusOn(item.id, "data-take");
                  }
                }}
                onsubmit={(event) => void take(event, item)}
                novalidate
              >
                <label class="check"
                  ><input
                    type="checkbox"
                    bind:checked={intoAlbum}
                  />アルバムに入れる</label
                >
                {#if labels.length > 0}
                  <ul class="tags" aria-label="貼るラベル">
                    {#each labels as name (name)}
                      <li>
                        <span>{name}</span>
                        <button
                          class="icon-btn"
                          type="button"
                          aria-label="「{name}」を外す"
                          title="外す"
                          onclick={() =>
                            (labels = labels.filter((one) => one !== name))}
                        >
                          <Icon name="x" />
                        </button>
                      </li>
                    {/each}
                  </ul>
                {/if}
                <LabelField
                  id="inbox-label-{item.id}"
                  label="ラベル（任意）"
                  onchoose={(name) => {
                    if (!labels.includes(name)) {
                      labels = [...labels, name];
                    }
                  }}
                />
                <label class="check"
                  ><input
                    type="checkbox"
                    bind:checked={intoEdit}
                  />加工の入力にする</label
                >
                <div class="row">
                  <button class="btn primary" type="submit" aria-busy={busy}>
                    {#if busy}<span class="spinner" aria-hidden="true"
                      ></span>{/if}受け取る
                  </button>
                  <button
                    class="btn"
                    type="button"
                    onclick={() => {
                      taking = null;
                      void focusOn(item.id, "data-take");
                    }}>やめる</button
                  >
                </div>
              </form>
            {:else}
              <!-- what the row is for in the accent, what throws it away in danger; the one
                   filled button of the screen is that of the form a row opens -->
              <div class="row">
                <button
                  class="btn accent"
                  type="button"
                  data-take
                  onclick={() => begin(item)}>受け取る…</button
                >
                <button
                  class="btn danger"
                  type="button"
                  data-throw
                  onclick={() => (throwing = item)}>捨てる</button
                >
              </div>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if throwing !== null}
  {@const item = throwing}
  <ConfirmModal
    title="預かった絵を捨てる"
    message={`「${item.sender}」から預かった絵を捨てます。棚には入りません。`}
    action="捨てる"
    onconfirm={() => void discard(item)}
    onclose={() => {
      const id = item.id;
      throwing = null;
      void focusOn(id, "data-throw");
    }}
  />
{/if}

<style lang="sass">
  // each picture handed in, in a card of its own
  .items
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    margin: 0
    padding: 0
    list-style: none

  // the picture beside what is told of it, in every window
  .item
    flex-direction: row
    align-items: flex-start
    gap: var(--sp-3)

  // the picture whole in a square, the check behind it alone
  .picture
    display: flex
    flex-shrink: 0
    align-items: flex-start
    justify-content: center
    width: 96px
    height: 96px

    // smaller in the narrowest window, for the two asks to stay side by side
    @media (max-width: 359px)
      width: 64px
      height: 64px

    @media (min-width: 768px)
      width: 128px
      height: 128px

    img
      display: block
      max-width: 100%
      max-height: 100%
      border-radius: var(--radius-sm)

  .text
    display: flex
    flex: 1
    flex-direction: column
    gap: var(--sp-1)
    min-width: 0

  p
    margin: 0

  .sender
    font-size: var(--fs-md)
    font-weight: 600
    line-height: 1.4
    overflow-wrap: anywhere

  .note
    font-size: var(--fs-sm)
    white-space: pre-wrap
    overflow-wrap: anywhere

  .about
    display: flex
    flex-wrap: wrap
    gap: 0 var(--sp-3)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  .row
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin-top: var(--sp-2)

  // how it is taken, under a hairline within its card
  .take
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin-top: var(--sp-2)
    padding-top: var(--sp-2)
    border-top: 1px solid var(--c-border-subtle)

  .check
    display: inline-flex
    align-items: center
    gap: var(--sp-2)
    min-height: 32px
    font-size: var(--fs-sm)
</style>
