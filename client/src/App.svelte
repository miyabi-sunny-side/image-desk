<script lang="ts">
  import { tick } from "svelte";

  import {
    fetchFinal,
    type Final,
    type Gacha,
    type HistoryEntry,
  } from "./lib/api";
  import CandidateViewer from "./lib/CandidateViewer.svelte";
  import { desk, loadDesk } from "./lib/desk.svelte";
  import { form } from "./lib/draft.svelte";
  import { feed } from "./lib/feed.svelte";
  import FinalList from "./lib/FinalList.svelte";
  import FinalViewer from "./lib/FinalViewer.svelte";
  import GachaFeed from "./lib/GachaFeed.svelte";
  import GachaForm from "./lib/GachaForm.svelte";
  import { dictionary } from "./lib/dictionary.svelte";
  import {
    follow,
    go,
    onDesk,
    PATHS,
    router,
    TITLES,
  } from "./lib/router.svelte";
  import Settings from "./lib/Settings.svelte";
  import { stageName } from "./lib/tagwords";
  import { moved, type Way } from "./lib/grid";
  import Header from "./lib/Header.svelte";
  import { action, editable, suppresses } from "./lib/keys";
  import KeysModal from "./lib/KeysModal.svelte";
  import { models } from "./lib/models.svelte";
  import { fields } from "./lib/fields.svelte";
  import { panels } from "./lib/panels.svelte";
  import TagBrowser from "./lib/TagBrowser.svelte";
  import HistoryModal from "./lib/HistoryModal.svelte";
  import SetEditor from "./lib/SetEditor.svelte";
  import SetsScreen from "./lib/SetsScreen.svelte";
  import LorasScreen from "./lib/LorasScreen.svelte";
  import EditForm from "./lib/EditForm.svelte";
  import InpaintDialog from "./lib/InpaintDialog.svelte";
  import ShelfScreen from "./lib/ShelfScreen.svelte";
  import { edit } from "./lib/edit.svelte";
  import { imports } from "./lib/imports.svelte";
  import { loras } from "./lib/loras.svelte";
  import CharactersScreen from "./lib/CharactersScreen.svelte";
  import CharacterChooser from "./lib/CharacterChooser.svelte";
  import CharacterEditor from "./lib/CharacterEditor.svelte";
  import { bundling } from "./lib/bundling.svelte";
  import { selection } from "./lib/selection.svelte";
  import TemplatesScreen from "./lib/TemplatesScreen.svelte";
  import ApplyChooser from "./lib/ApplyChooser.svelte";
  import { applying } from "./lib/applying.svelte";
  import AlbumScreen from "./lib/AlbumScreen.svelte";
  import InboxScreen from "./lib/InboxScreen.svelte";
  import LabelDialog from "./lib/LabelDialog.svelte";
  import { album } from "./lib/album.svelte";
  import { labeling } from "./lib/labeling.svelte";
  import ConfirmModal from "./lib/ConfirmModal.svelte";

  type Region = "candidates" | "finals" | "album" | "runs";

  /** The picture shown in a viewer: a candidate, or a finished picture. */
  let viewing = $state<{
    kind: "candidate" | "final";
    id: number;
    /** Where it was opened among: the album's pictures are gone through as they are shown. */
    from?: Region;
  } | null>(null);
  let keysOpen = $state(false);
  let now = $state(Date.now());
  /** The cell the keys go back to once the viewer closes. */
  let back: { region: Region; id: number } | null = null;
  /** What held the keys before the list of the keys opened. */
  let beforeKeys: HTMLElement | null = null;

  $effect(() => {
    void loadDesk();
    void feed.start();
    dictionary.start();
    loras.start();
    void album.load();
    const following = follow();
    return () => {
      feed.stop();
      dictionary.stop();
      loras.stop();
      following();
    };
  });

  /** A fetch of the tag dictionary or a LoRA running, told in the header wherever the page
   * is. */
  const activity = $derived.by(() => {
    const progress = dictionary.status?.fetch;
    if (progress === undefined || progress.state !== "running") {
      const lora = loras.fetching;
      if (lora === null) {
        return null;
      }
      return lora.share === null
        ? "LoRA 取得中"
        : `LoRA ${Math.round(lora.share * 100)}%`;
    }
    // the share is of the stage, so the stage is told with it
    const stage =
      progress.stage === null ? "準備中" : stageName(progress.stage);
    const share = dictionary.share;
    return share === null
      ? `辞典 ${stage}`
      : `辞典 ${stage} ${Math.round(share * 100)}%`;
  });

  /** Back to the gachas: the keys go on from the cell they act on there. */
  function home() {
    go("gacha");
    void focusCell("candidates", feed.current);
  }

  /** Goes to the desk `to`; the keys go on from its prompt, else from the cell they act on. */
  function toDesk(to: "gacha" | "edit") {
    if (router.screen === to) {
      return;
    }
    const fromDesk = onDesk(router.screen);
    go(to);
    if (fromDesk) {
      // the strip and the gachas stay as they were beside the form
      return;
    }
    void focusCell("candidates", feed.current);
  }

  // the times of the gachas are told against a clock that moves
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(timer);
  });

  /** The cell of `id` in `region`, else the one the keys act on there. */
  function cellOf(region: Region, id: number | null): HTMLElement | null {
    const holder = document.querySelector(`[data-region="${region}"]`);
    return (
      holder?.querySelector<HTMLElement>(`[data-cell][data-id="${id}"]`) ??
      holder?.querySelector<HTMLElement>('[data-cell][tabindex="0"]') ??
      null
    );
  }

  async function focusCell(region: Region, id: number | null) {
    await tick();
    cellOf(region, id)?.focus();
  }

  function openCandidate(id: number) {
    back = { region: "candidates", id };
    viewing = { kind: "candidate", id };
  }

  function moveTo(id: number) {
    back = { region: "candidates", id };
    feed.current = id;
    viewing = { kind: "candidate", id };
  }

  /** Opens finished picture `id`; from a candidate, the keys go back to it. */
  function openFinal(id: number, from: Region = "finals") {
    if (from !== "candidates" || back === null) {
      back = { region: from, id };
    }
    viewing = { kind: "final", id, from };
  }

  /** Hands finished picture `id` on to the edit, as its last picture: the edit is shown, and
   * the keys stay where they were, to hand on more. */
  function relay(id: number, fromViewer: boolean) {
    if (fromViewer) {
      closeViewer();
    }
    if (router.screen !== "edit") {
      go("edit");
    }
    edit.add(id);
  }

  /** The picture a part of which is drawn again, while it is. */
  let inpainting = $state<Final | null>(null);
  /** Where the keys go back to once the drawing again is closed. */
  let beforeInpaint: { region: Region; id: number } | HTMLElement | null = null;

  /** Opens finished picture `target` to draw a part of it again, over what was shown: the
   * keys go into it, and back to where it was opened from once it closes. */
  async function inpaint(target: Final | number) {
    const opener =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    const final =
      typeof target === "number"
        ? (feed.finals.find((one) => one.id === target) ??
          (await fetchFinal(target).catch(() => null)))
        : target;
    if (final === null) {
      return;
    }
    if (viewing !== null) {
      // from a viewer, back to the cell it was opened from, once the drawing again is closed
      viewing = null;
      beforeInpaint = back;
      back = null;
    } else {
      beforeInpaint = opener;
    }
    inpainting = final;
  }

  function closeInpaint() {
    inpainting = null;
    const to = beforeInpaint;
    beforeInpaint = null;
    if (to instanceof HTMLElement) {
      void tick().then(() => {
        if (to.isConnected && !(to as HTMLButtonElement).disabled) {
          to.focus();
        } else {
          fields.element("positive")?.focus();
        }
      });
    } else if (to !== null) {
      void focusCell(to.region, to.id);
    }
  }

  /** Pictures dropped on the desks or the shelf are brought onto it. */
  function dropping(event: DragEvent): boolean {
    return (
      (onDesk(router.screen) || router.screen === "shelf") &&
      event.dataTransfer?.types.includes("Files") === true
    );
  }

  /** How deep a drag of files is in the page, as it went into and out of its parts: while
   * it is, the page shows that they can be dropped. */
  let dragged = $state(0);

  function ondragenter(event: DragEvent) {
    if (dropping(event)) {
      dragged += 1;
    }
  }

  function ondragleave(event: DragEvent) {
    if (dropping(event)) {
      dragged = Math.max(0, dragged - 1);
    }
  }

  function ondragover(event: DragEvent) {
    if (dropping(event)) {
      event.preventDefault();
    }
  }

  function ondrop(event: DragEvent) {
    dragged = 0;
    if (dropping(event)) {
      event.preventDefault();
      void imports.bring(event.dataTransfer?.files ?? []);
    }
  }

  /** A picture pasted, wherever it is pasted, is brought onto the shelf: what is pasted as
   * words is left to the field. */
  function onpaste(event: ClipboardEvent) {
    if (!(onDesk(router.screen) || router.screen === "shelf")) {
      return;
    }
    const pictures = [...(event.clipboardData?.files ?? [])].filter((file) =>
      file.type.startsWith("image/"),
    );
    if (pictures.length > 0) {
      event.preventDefault();
      void imports.bring(pictures);
    }
  }

  function closeViewer() {
    viewing = null;
    const to = back;
    back = null;
    if (to !== null) {
      void focusCell(to.region, to.id);
    }
  }

  function reuse(gacha: Gacha) {
    form.fill(gacha.recipe, gacha.candidates.length);
  }

  /** `f` on candidate `id`: asks for its finished picture, or opens it once drawn. */
  function finalOf(id: number) {
    const found = feed.find(id);
    const candidate = found?.gacha.candidates[found.index];
    if (candidate === undefined || candidate.state !== "done") {
      return;
    }
    const mark = candidate.final;
    if (mark?.state === "done") {
      back = { region: "candidates", id };
      openFinal(mark.id, "candidates");
    } else if (mark?.state !== "waiting" && mark?.state !== "running") {
      void feed.attempt(() => feed.askFinal(id));
    }
  }

  /** How many cells a row of `grid` holds, as it is laid out. */
  function columns(grid: Element): number {
    const cells = [...grid.querySelectorAll("[data-cell]")];
    const top = cells[0]?.getBoundingClientRect().top;
    return cells.filter(
      (cell) => Math.abs(cell.getBoundingClientRect().top - (top ?? 0)) < 1,
    ).length;
  }

  /** Puts the keys on the cell `way` of `cell`, among the grids down the page: the strip of
   * the finished pictures, then the candidates of each gacha. */
  function move(cell: HTMLElement, way: Way) {
    const grids = [...document.querySelectorAll("main .cells")];
    const cellsOf = (grid: Element) => [
      ...grid.querySelectorAll<HTMLElement>("[data-cell]"),
    ];
    const gacha = grids.findIndex((grid) => grid.contains(cell));
    if (gacha < 0) {
      return;
    }
    const to = moved(
      grids.map((grid) => cellsOf(grid).length),
      grids.map(columns),
      { gacha, index: cellsOf(grids[gacha]).indexOf(cell) },
      way,
    );
    cellsOf(grids[to.gacha])[to.index]?.focus();
  }

  /** A control that goes away (or is made unusable) while it holds the keys leaves them
   * nowhere: unless what made it go puts them somewhere at once, they go on to the dialog on
   * top, else to the place of the screen. */
  $effect(() => {
    let held: HTMLElement | null = null;
    const hold = (event: FocusEvent) => {
      if (event.target instanceof HTMLElement) {
        held = event.target;
      }
    };
    const lost = () => {
      const was = held;
      if (
        was === null ||
        (was.isConnected && (was as HTMLButtonElement).disabled !== true)
      ) {
        return;
      }
      // what made it go is given its turn to put the keys somewhere first
      setTimeout(() => {
        if (
          held === was &&
          (document.activeElement ?? document.body) === document.body
        ) {
          held = null;
          placeKeys();
        }
      });
    };
    const watching = new MutationObserver(lost);
    watching.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["disabled"],
    });
    document.addEventListener("focusin", hold);
    return () => {
      watching.disconnect();
      document.removeEventListener("focusin", hold);
    };
  });

  /** Puts the keys on the dialog on top (what it marks, else its first control), else on the
   * cell the keys act on in the screen, else on its heading. */
  function placeKeys() {
    const open = document.querySelectorAll<HTMLElement>('[aria-modal="true"]');
    const top = open[open.length - 1];
    if (top !== undefined) {
      (
        top.querySelector<HTMLElement>("[data-autofocus]") ??
        top.querySelector<HTMLElement>(
          "button:not(:disabled), a[href], input, select, textarea",
        ) ??
        top
      ).focus();
      return;
    }
    for (const place of [
      'main [data-cell][tabindex="0"]',
      "main #positive",
      "main h1",
    ]) {
      const found = document.querySelector<HTMLElement>(place);
      if (found !== null) {
        found.focus();
        return;
      }
    }
  }

  /** A held Enter does not press a button again, nor send the form again: what it opens or
   * puts the keys on is not pressed by it either (DESIGN.md, キー操作). */
  $effect(() => {
    window.addEventListener("keydown", holdEnter, true);
    return () => window.removeEventListener("keydown", holdEnter, true);
  });

  function holdEnter(event: KeyboardEvent) {
    const target = event.target instanceof Element ? event.target : null;
    if (
      event.key === "Enter" &&
      event.repeat &&
      target?.closest("button, a[href], input, select, summary") != null
    ) {
      event.preventDefault();
    }
  }

  function onkeydown(event: KeyboardEvent) {
    // what is done already, and what an IME takes, is not the page's
    if (event.defaultPrevented || event.keyCode === 229) {
      return;
    }
    // the browser's search bar never opens over the page: what Ctrl+K does in a list (of the
    // candidates, of the history) is done by then, and elsewhere it does nothing
    if (suppresses(event)) {
      event.preventDefault();
      return;
    }
    const target = event.target instanceof Element ? event.target : null;
    const everywhere = action(event, editable(target) ? "field" : "list");
    // the history opens wherever the keys are, and the page is not loaded again
    if (everywhere === "history") {
      event.preventDefault();
      openHistory();
      return;
    }
    // the browser's save is never the page's: on the gachas, the prompt the keys are in, else
    // the one used last, is kept as a set
    if (everywhere === "save") {
      event.preventDefault();
      if (
        onDesk(router.screen) &&
        document.querySelector('[aria-modal="true"]') === null
      ) {
        panels.save(
          target?.id === "positive" || target?.id === "negative"
            ? target.id
            : fields.last,
        );
      }
      return;
    }
    // the list of the keys opens over a viewer as well
    if (
      !keysOpen &&
      !editable(target) &&
      action(event, "list") === "help" &&
      document.querySelector("nav.menu") === null
    ) {
      event.preventDefault();
      openKeys();
      return;
    }
    // the desks are gone to from any screen, but from a field, a dialog, the menu or the panel
    // of the words, whose keys are theirs
    const desk = action(event, "list");
    if (
      (desk === "gachas" || desk === "edits") &&
      !editable(target) &&
      target?.closest(".tag-browser") == null &&
      document.querySelector('[aria-modal="true"], nav.menu') === null
    ) {
      event.preventDefault();
      toDesk(desk === "edits" ? "edit" : "gacha");
      return;
    }
    // dialogs and the menu answer their own keys; the keys of the list are the desks' and the
    // shelf's
    if (
      document.querySelector('[aria-modal="true"], nav.menu') !== null ||
      !(
        onDesk(router.screen) ||
        router.screen === "shelf" ||
        router.screen === "album"
      )
    ) {
      return;
    }
    if (action(event, editable(target) ? "field" : "list") === "tags") {
      event.preventDefault();
      toggleTags(event.key === "t", target);
      return;
    }
    if (editable(target)) {
      if (target?.closest("form.gacha-form, form.edit-form") == null) {
        return;
      }
      const act = action(event, "field");
      if (act === "submit") {
        event.preventDefault();
        if (router.screen === "edit") {
          void edit.submit();
        } else {
          void form.submit(models.chosen);
        }
      } else if (act === "leave") {
        event.preventDefault();
        (target as HTMLElement).blur();
        void focusCell("candidates", feed.current);
      }
      return;
    }
    const act = action(event, "list");
    if (act === null) {
      return;
    }
    const cell = target?.closest<HTMLElement>("[data-cell]") ?? null;
    const named = cell?.closest("[data-region]")?.getAttribute("data-region");
    const region: Region =
      named === "finals" || named === "album" ? named : "candidates";
    /** A finished picture the keys are on, drawn: of the shelf or the album. */
    const picture =
      cell !== null &&
      region !== "candidates" &&
      cell.dataset.state !== "waiting" &&
      cell.dataset.state !== "running" &&
      cell.dataset.state !== "failed" &&
      cell.dataset.state !== "cancelled"
        ? Number(cell.dataset.id)
        : null;
    switch (act) {
      case "left":
      case "right":
      case "up":
      case "down":
        event.preventDefault();
        if (cell === null) {
          void focusCell("candidates", feed.current);
        } else {
          move(cell, act);
        }
        return;
      case "final":
        if (cell !== null) {
          event.preventDefault();
          const id = Number(cell.dataset.id);
          if (region === "candidates") {
            finalOf(id);
          } else {
            openFinal(id, region === "album" ? "album" : "finals");
          }
        }
        return;
      case "prompt":
        // the prompt of the desk shown: the gachas' or the instruction of the edits
        event.preventDefault();
        (fields.element("positive") ?? form.prompt)?.focus();
        return;
      case "relay":
        if (cell !== null && region !== "candidates") {
          event.preventDefault();
          relay(Number(cell.dataset.id), false);
        }
        return;
      // the pictures of the shelf are chosen, a drawn one at a time, to do one thing with
      case "select":
        if (
          picture !== null &&
          (router.screen === "shelf" || router.screen === "album")
        ) {
          event.preventDefault();
          selection.toggle(picture);
        }
        return;
      case "unselect":
        if (
          (router.screen === "shelf" || router.screen === "album") &&
          selection.on
        ) {
          event.preventDefault();
          selection.stop();
          void focusCell(
            router.screen === "album" ? "album" : "finals",
            router.screen === "album"
              ? Number(cell?.dataset.id)
              : feed.currentFinal,
          );
        }
        return;
      // a picture in the album or out of it, by one key
      case "album":
        if (picture !== null) {
          event.preventDefault();
          void album.toggle(picture, cell?.dataset.album !== undefined);
        }
        return;
      // the labels of the pictures chosen, else of the one the keys are on
      case "label":
        if (selection.on && selection.ids.length > 0) {
          event.preventDefault();
          labeling.open(selection.ids);
        } else if (picture !== null) {
          event.preventDefault();
          labeling.open([picture]);
        }
        return;
    }
  }

  /** Opens the words by their categories; when they are open, puts the keys in them from
   * outside, and closes them from inside (`into`, the t of the gachas, only puts them in). */
  function toggleTags(into: boolean, target: Element | null) {
    if (!panels.tags) {
      panels.openTags(target instanceof HTMLElement ? target : null);
    } else if (into || target?.closest(".tag-browser") == null) {
      document
        .querySelector<HTMLElement>('.tag-browser [data-place][tabindex="0"]')
        ?.focus();
    } else {
      panels.closeTags();
    }
  }

  /** What held the keys before the history opened. */
  let beforeHistory: HTMLElement | null = null;

  /** Opens the history over the gachas, or puts the keys in it when it is open. */
  function openHistory() {
    if (panels.history) {
      document.getElementById("history-search")?.focus();
      return;
    }
    if (!onDesk(router.screen)) {
      go("gacha");
    }
    beforeHistory =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    panels.history = true;
  }

  function closeHistory() {
    panels.history = false;
    const to = beforeHistory;
    beforeHistory = null;
    void tick().then(() => (to?.isConnected ? to : form.prompt)?.focus());
  }

  async function recall(entry: HistoryEntry, whole: boolean) {
    panels.history = false;
    beforeHistory = null;
    // an edit comes back on the edits, a gacha's prompts on the gachas
    const to = entry.kind === "edit" ? "edit" : "gacha";
    if (router.screen !== to) {
      go(to);
    }
    await tick();
    if (to === "edit") {
      await edit.recall(entry);
    } else {
      form.recall(entry, whole);
    }
  }

  /** The set kept, or not: the keys go back to the prompt it came from. */
  function saved() {
    const from = panels.saving?.from ?? "positive";
    panels.saving = null;
    void tick().then(() => fields.element(from)?.focus());
  }

  // the panel at the bottom of a narrow window keeps what the keys bring into view above it
  $effect(() => {
    document.documentElement.classList.toggle(
      "sheet-open",
      panels.tags && onDesk(router.screen),
    );
  });

  // the panel is of the gachas
  $effect(() => {
    if (!onDesk(router.screen)) {
      panels.tags = false;
    }
  });

  /** Opens the list of the keys; once it closes, the keys go back to `back`, else to what
   * held them. */
  function openKeys(back?: HTMLElement) {
    beforeKeys =
      back ??
      (document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null);
    keysOpen = true;
  }

  function closeKeys() {
    keysOpen = false;
    const to = beforeKeys;
    beforeKeys = null;
    void tick().then(() => to?.focus());
  }
</script>

<svelte:window
  {onkeydown}
  {ondragenter}
  {ondragleave}
  {ondragover}
  {ondrop}
  ondragend={() => (dragged = 0)}
  {onpaste}
/>

<svelte:head>
  <title>{TITLES[router.screen]} - image-desk</title>
</svelte:head>

<Header
  onkeys={(back) => openKeys(back)}
  onhome={home}
  {activity}
  standing={[
    ...(feed.holds.length > 0
      ? [{ label: "待機列を停止中", onopen: () => go("settings") }]
      : []),
    ...(feed.inbox > 0
      ? [{ label: `受信箱 ${feed.inbox}`, onopen: () => go("inbox") }]
      : []),
  ]}
  screens={[
    {
      label: "ガチャ",
      current: router.screen === "gacha",
      onopen: () => toDesk("gacha"),
      primary: true,
      href: PATHS.gacha,
    },
    {
      label: "加工",
      current: router.screen === "edit",
      onopen: () => toDesk("edit"),
      primary: true,
      href: PATHS.edit,
    },
    {
      label: "棚",
      current: router.screen === "shelf",
      onopen: () => go("shelf"),
      primary: true,
      href: PATHS.shelf,
    },
    {
      label: "アルバム",
      current: router.screen === "album",
      onopen: () => go("album"),
      primary: true,
      href: PATHS.album,
    },
    {
      label: "キャラクター",
      current: router.screen === "characters",
      onopen: () => go("characters"),
      primary: true,
      href: PATHS.characters,
    },
    {
      label: "LoRA",
      current: router.screen === "loras",
      onopen: () => go("loras"),
      primary: true,
      href: PATHS.loras,
    },
    {
      label: "型と流れ",
      current: router.screen === "templates",
      onopen: () => go("templates"),
      group: "prompts",
    },
    {
      label: "プロンプトセット",
      current: router.screen === "sets",
      onopen: () => go("sets"),
      group: "prompts",
    },
    {
      label: "プロンプト履歴",
      current: false,
      onopen: openHistory,
      group: "prompts",
    },
    {
      label: feed.inbox > 0 ? `受信箱（${feed.inbox}）` : "受信箱",
      current: router.screen === "inbox",
      onopen: () => go("inbox"),
      group: "pictures",
    },
    {
      label: "設定",
      current: router.screen === "settings",
      onopen: () => go("settings"),
      group: "settings",
    },
  ]}
/>

<main
  class="content desk"
  class:gacha={onDesk(router.screen)}
  class:beside={onDesk(router.screen) && panels.tags}
  data-state={desk.state}
  data-screen={router.screen}
>
  {#if desk.state === "loading"}
    <p class="state">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {:else if desk.state === "error"}
    <div class="state-wrap">
      <p class="state error">読み込みに失敗しました</p>
      <button class="btn" type="button" onclick={() => void loadDesk()}>
        再試行
      </button>
    </div>
  {:else if router.screen === "settings"}
    <Settings />
  {:else if router.screen === "sets"}
    <SetsScreen />
  {:else if router.screen === "loras"}
    <LorasScreen />
  {:else if router.screen === "characters"}
    <CharactersScreen />
  {:else if router.screen === "templates"}
    <TemplatesScreen onopen={(id) => openFinal(id, "runs")} />
  {:else if router.screen === "album"}
    <AlbumScreen onopen={(id) => openFinal(id, "album")} />
  {:else if router.screen === "inbox"}
    <InboxScreen />
  {:else if router.screen === "shelf"}
    <ShelfScreen onopen={(id) => openFinal(id)} />
  {:else}
    <aside class="side">
      {#if router.screen === "edit"}
        <EditForm oninpaint={(id) => void inpaint(id)} />
      {:else}
        <GachaForm />
      {/if}
    </aside>
    <div class="pictures">
      <FinalList onopen={(id) => openFinal(id)} />
      <GachaFeed {now} onopen={openCandidate} onreuse={reuse} />
    </div>
    {#if panels.tags}
      <TagBrowser />
    {/if}
  {/if}
</main>

{#if viewing?.kind === "candidate"}
  <CandidateViewer
    id={viewing.id}
    onmove={moveTo}
    onclose={closeViewer}
    onfinal={(id) => openFinal(id, "candidates")}
  />
{:else if viewing?.kind === "final"}
  <FinalViewer
    id={viewing.id}
    onmove={(id) =>
      openFinal(
        id,
        viewing?.from === "album" || viewing?.from === "runs"
          ? viewing.from
          : "finals",
      )}
    list={viewing.from === "album"
      ? album.shown
      : viewing.from === "runs"
        ? []
        : undefined}
    total={viewing.from === "album" ? album.shownTotal : undefined}
    onclose={closeViewer}
    onrelay={(id) => relay(id, true)}
    oninpaint={(final) => void inpaint(final)}
    onbundle={(id) => bundling.add([id], "viewer")}
  />
{/if}

{#if bundling.asked?.step === "choose"}
  {@const count = bundling.asked.ids.length}
  <CharacterChooser
    title="キャラクターへ足す"
    lead="{count}枚を、選んだキャラクターの束の後ろへ足します"
    tell={(character) => `${character.pictures.length}枚`}
    oncreate={() =>
      bundling.create(
        bundling.asked?.ids ?? [],
        bundling.asked?.from ?? "viewer",
      )}
    onchoose={(character) => void bundling.into(character)}
    onclose={() => bundling.close()}
  />
{:else if bundling.asked?.step === "create"}
  <CharacterEditor
    pictures={bundling.asked.ids}
    onclose={(saved) => bundling.made(saved)}
  />
{/if}

{#if panels.history && desk.state === "ready"}
  <HistoryModal
    {now}
    onrestore={recall}
    onclose={closeHistory}
    first={router.screen === "edit" ? "edit" : "gacha"}
  />
{/if}

{#if inpainting !== null}
  <InpaintDialog picture={inpainting} onclose={closeInpaint} />
{/if}

{#if panels.saving !== null}
  <SetEditor body={panels.saving.body} onclose={saved} />
{/if}

{#if album.asking !== null}
  {@const asked = album.asking}
  <ConfirmModal
    title="アルバムから外す"
    message={`${asked.ids.length}枚をアルバムから外します。ラベル${asked.labels
      .map((name) => `「${name}」`)
      .join("")}もはがれます。絵は棚に残ります。`}
    action="外す"
    onconfirm={() => void album.answer(true)}
    onclose={() => void album.answer(false)}
  />
{/if}

{#if labeling.asked !== null}
  <LabelDialog ids={labeling.asked.ids} onclose={() => labeling.close()} />
{/if}

{#if applying.asked !== null}
  <ApplyChooser
    count={applying.asked.ids.length}
    onclose={() => applying.close()}
  />
{/if}

{#if dragged > 0}
  <div class="drop" role="status">
    <p>ここに落とすと棚に取り込みます（PNG・JPEG・WebP）</p>
  </div>
{/if}

{#if keysOpen}
  <KeysModal screen={router.screen} onclose={closeKeys} />
{/if}

<style lang="sass">
  .desk
    display: flex
    flex-direction: column
    gap: var(--sp-5)

  .side, .pictures
    display: flex
    flex-direction: column
    gap: var(--sp-5)
    min-width: 0

  // wide windows hold the form beside the pictures (DESIGN.md, ガチャの画面)
  @media (min-width: 1024px)
    .desk.gacha[data-state="ready"]
      display: grid
      grid-template-columns: 400px minmax(0, 1fr)
      align-items: start
      max-width: 1600px

    // the panel of the words takes the right of the window: the pictures go left of it, in
    // fewer columns, and nothing lies under it
    .desk.gacha.beside
      margin-right: var(--panel-w)

  // files dragged over the page: where they go, over all of it, taking nothing from it
  .drop
    position: fixed
    inset: var(--sp-2)
    z-index: 30
    display: flex
    align-items: center
    justify-content: center
    border: 2px dashed var(--c-accent)
    border-radius: var(--radius-lg)
    background: color-mix(in srgb, var(--c-surface-raised) 70%, transparent)
    pointer-events: none

    p
      margin: 0
      padding: var(--sp-2) var(--sp-3)
      border-radius: var(--radius-sm)
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      font-weight: 600

  // a narrow window lets the end of the page come above the panel at the bottom
  @media (max-width: 1023px)
    .desk.gacha.beside
      padding-bottom: calc(var(--sheet-h) + var(--sp-4))
</style>
