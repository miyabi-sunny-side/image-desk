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
        edit.add(final.id);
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

<section class="inbox" aria-labelledby="inbox-title">
  <h1 id="inbox-title" tabindex="-1">受信箱</h1>
  {#if told !== null}
    <p class="told" role="status">{told}</p>
  {/if}
  {#if failed !== null}
    <p class="error" role="alert">{failed}</p>
  {/if}
  {#if reading === "loading"}
    <p class="muted">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if reading === "error"}
    <p class="muted">
      読み込めませんでした
      <button class="btn" type="button" onclick={() => void load()}
        >再試行</button
      >
    </p>
  {:else if items.length === 0}
    <p class="muted">
      預かった絵はありません。ほかの道具が絵を預けると、ここに並びます
    </p>
  {:else}
    <ul class="list">
      {#each items as item (item.id)}
        <li data-item={item.id}>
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
                  <ul class="chosen-labels" aria-label="貼るラベル">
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
                  <button
                    class="btn primary-small"
                    type="submit"
                    aria-busy={busy}
                  >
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
              <div class="row">
                <button
                  class="btn"
                  type="button"
                  data-take
                  onclick={() => begin(item)}>受け取る…</button
                >
                <button
                  class="btn"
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
  .inbox
    display: flex
    flex-direction: column
    gap: var(--sp-4)
    width: 100%
    max-width: 720px
    margin: 0 auto

  h1
    margin: 0
    font-size: var(--fs-xl)
    font-weight: 600

    &:focus
      outline: none

  p
    margin: 0

  .muted
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .told
    font-size: var(--fs-sm)

  .error
    color: var(--c-danger)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

  .list
    margin: 0
    padding: 0
    list-style: none
    border-top: 1px solid var(--c-border)

    > li
      display: flex
      align-items: flex-start
      gap: var(--sp-3)
      padding: var(--sp-3) 0
      border-bottom: 1px solid var(--c-border)

  // the picture whole in a square of 96px, the check behind it alone
  .picture
    display: flex
    flex-shrink: 0
    align-items: center
    justify-content: center
    width: 96px
    height: 96px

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

  .sender
    font-weight: 600
    overflow-wrap: anywhere

  .note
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
    margin-top: var(--sp-1)

  .take
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin-top: var(--sp-1)
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)

  .check
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 32px
    font-size: var(--fs-sm)

  .chosen-labels
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)
    margin: 0
    padding: 0
    list-style: none

    li
      display: inline-flex
      align-items: center
      padding-left: var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      font-size: var(--fs-sm)

    .icon-btn
      width: 28px
      height: 28px

  .primary-small
    border-color: var(--c-accent)
    background: var(--c-accent)
    color: var(--c-surface-raised)
    font-weight: 600
</style>
