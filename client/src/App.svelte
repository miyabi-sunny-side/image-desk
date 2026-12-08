<script lang="ts">
  import { tick, untrack } from "svelte";

  import type { Choice } from "./lib/actionMenu";
  import {
    createTurnaround,
    extractPoseFromPicture,
    fetchFinal,
    finalPicture,
    type Final,
    type Gacha,
    type HistoryEntry,
  } from "./lib/api";
  import ContextMenu from "./lib/ContextMenu.svelte";
  import { menuPoint, type Point } from "./lib/contextMenu";
  import { candidateChoices, finalChoices } from "./lib/imageActions";
  import { working } from "./lib/working.svelte";
  import CandidateViewer from "./lib/CandidateViewer.svelte";
  import { desk, loadDesk } from "./lib/desk.svelte";
  import { form } from "./lib/draft.svelte";
  import { SEED_MAX } from "./lib/form";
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
    router,
    TITLES,
    type Screen,
  } from "./lib/router.svelte";
  import Settings from "./lib/Settings.svelte";
  import { stageName } from "./lib/tagwords";
  import { moved, type Way } from "./lib/grid";
  import ContextBar from "./lib/ContextBar.svelte";
  import Nav from "./lib/Nav.svelte";
  import Status from "./lib/Status.svelte";
  import { thumbs } from "./lib/thumbs.svelte";
  import { viewport } from "./lib/viewport.svelte";
  import { action, editable, suppresses } from "./lib/keys";
  import KeysModal from "./lib/KeysModal.svelte";
  import { editsPictures, models } from "./lib/models.svelte";
  import { fields } from "./lib/fields.svelte";
  import { panels } from "./lib/panels.svelte";
  import TagBrowser from "./lib/TagBrowser.svelte";
  import HistoryModal from "./lib/HistoryModal.svelte";
  import SetEditor from "./lib/SetEditor.svelte";
  import SetsScreen from "./lib/SetsScreen.svelte";
  import LorasScreen from "./lib/LorasScreen.svelte";
  import EditForm from "./lib/EditForm.svelte";
  import Img2ImgDialog, {
    type Img2ImgInitial,
  } from "./lib/Img2ImgDialog.svelte";
  import InpaintDialog from "./lib/InpaintDialog.svelte";
  import ShelfScreen from "./lib/ShelfScreen.svelte";
  import { edit } from "./lib/edit.svelte";
  import { imports } from "./lib/imports.svelte";
  import { loras } from "./lib/loras.svelte";
  import CharactersScreen from "./lib/CharactersScreen.svelte";
  import Models3dScreen from "./lib/Models3dScreen.svelte";
  import PosesScreen from "./lib/PosesScreen.svelte";
  import CharacterChooser from "./lib/CharacterChooser.svelte";
  import CharacterEditor from "./lib/CharacterEditor.svelte";
  import { bundling } from "./lib/bundling.svelte";
  import { selection } from "./lib/selection.svelte";
  import TemplatesScreen from "./lib/TemplatesScreen.svelte";
  import TurnaroundPanel from "./lib/TurnaroundPanel.svelte";
  import ApplyChooser from "./lib/ApplyChooser.svelte";
  import { applying } from "./lib/applying.svelte";
  import AlbumScreen from "./lib/AlbumScreen.svelte";
  import InboxScreen from "./lib/InboxScreen.svelte";
  import LabelDialog from "./lib/LabelDialog.svelte";
  import { album } from "./lib/album.svelte";
  import { labeling } from "./lib/labeling.svelte";
  import { poseExtract } from "./lib/poseExtract.svelte";
  import ConfirmModal from "./lib/ConfirmModal.svelte";
  import Icon from "./lib/Icon.svelte";
  import Modal from "./lib/Modal.svelte";

  type Region = "candidates" | "finals" | "album" | "runs";

  /** The picture shown in a viewer: a candidate, or a finished picture. */
  let viewing = $state<{
    kind: "candidate" | "final";
    id: number;
    /** Where it was opened among: the album's pictures are gone through as they are shown. */
    from?: Region;
  } | null>(null);
  let keysOpen = $state(false);
  /** Whether the key list shows all major shortcut groups (opened from Settings). */
  let keysAll = $state(false);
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
    const detachPoseExtract = poseExtract.attach();
    return () => {
      feed.stop();
      dictionary.stop();
      loras.stop();
      following();
      detachPoseExtract();
    };
  });

  $effect(() => {
    if (feed.reads > 0 && poseExtract.active.length > 0) {
      void poseExtract.pollNow();
    }
  });

  /** A fetch of the tag dictionary or a LoRA running, told wherever the page is. */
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

  /** What stays until it is changed, each leading to where it is: the queue held; and where
   * no rail tells it, what waits in the inbox. */
  const standing = $derived([
    ...(feed.holds.length > 0
      ? [
          {
            label: "待機列を停止中",
            icon: "circle-pause",
            onopen: () => go("settings"),
          },
        ]
      : []),
    ...(!viewport.wide && feed.inbox > 0
      ? [
          {
            label: `受信箱 ${feed.inbox}`,
            icon: "inbox",
            onopen: () => go("inbox"),
          },
        ]
      : []),
  ]);

  /** The desk shown, if the screen is one. */
  const shownDesk = $derived(
    router.screen === "gacha" || router.screen === "edit"
      ? router.screen
      : null,
  );
  /** The desk the bar is of, once the page is read. */
  const barDesk = $derived(desk.state === "ready" ? shownDesk : null);
  /** The pictures the desk shows beside its form. */
  const view = $derived(shownDesk === null ? null : panels.views[shownDesk]);

  /** Shows the screen `to` from the rail or the menu. */
  function open(to: Screen) {
    if (to === "gacha" || to === "edit") {
      toDesk(to);
    } else {
      go(to);
    }
  }

  /** The active picture grid region and focused cell ID for the current screen and tab. */
  function activeGrid(): { region: Region; id: number | null } {
    if (router.screen === "album") {
      return { region: "album", id: null };
    }
    if (router.screen === "shelf" || view === "shelf") {
      return { region: "finals", id: feed.currentFinal };
    }
    return { region: "candidates", id: feed.current };
  }

  /** Back to the gachas: the keys go on from the cell they act on there. */
  function home() {
    go("gacha");
    const target = activeGrid();
    void focusCell(target.region, target.id);
  }

  /** Goes to the desk `to`; the keys go on from its prompt, else from the cell they act on. */
  function toDesk(to: "gacha" | "edit") {
    if (router.screen === to) {
      return;
    }
    const fromDesk = onDesk(router.screen);
    go(to);
    if (fromDesk) {
      // the keys stay where they were, beside the form
      return;
    }
    const target = activeGrid();
    void focusCell(target.region, target.id);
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
    // what it is handed to is shown
    panels.showSide(true);
    edit.relay(id);
  }

  /** The picture a part of which is drawn again, while it is. */
  let inpainting = $state<Final | null>(null);
  /** Where the keys go back to once the drawing again is closed. */
  let beforeInpaint: { region: Region; id: number } | HTMLElement | null = null;
  /** The picture being redrawn with SDXL img2img, while the dialog is open. */
  let img2imgPicture = $state<Final | null>(null);
  /** Optional prefill values when reopening img2img from prompt history. */
  let img2imgInitial = $state<Img2ImgInitial | undefined>(undefined);
  /** Where focus returns once the img2img dialog closes. */
  let beforeImg2Img: { region: Region; id: number } | HTMLElement | null = null;

  async function openImg2Img(target: Final | number, initial?: Img2ImgInitial) {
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
      viewing = null;
      beforeImg2Img = back;
      back = null;
    } else {
      beforeImg2Img = opener;
    }
    img2imgInitial = initial;
    img2imgPicture = final;
  }

  function closeImg2Img() {
    img2imgPicture = null;
    img2imgInitial = undefined;
    const to = beforeImg2Img;
    beforeImg2Img = null;
    if (to instanceof HTMLElement) {
      void tick().then(() => {
        if (to.isConnected && !(to as HTMLButtonElement).disabled) {
          to.focus();
        } else {
          void toPrompt();
        }
      });
    } else if (to !== null) {
      void focusCell(to.region, to.id);
    }
  }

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
          void toPrompt();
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

  /** Brings `files` onto the shelf: on a desk, the finished pictures are shown, where they
   * come and where one refused is told. */
  function bring(files: Iterable<File>) {
    if (shownDesk !== null) {
      panels.views[shownDesk] = "shelf";
    }
    void imports.bring(files);
  }

  function ondrop(event: DragEvent) {
    dragged = 0;
    if (dropping(event)) {
      event.preventDefault();
      bring(event.dataTransfer?.files ?? []);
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
      bring(pictures);
    }
  }

  function closeViewer() {
    viewing = null;
    const to = back;
    back = null;
    if (to !== null) {
      void backTo(to.region, to.id);
    }
  }

  /** Shows the form, and puts the keys in the prompt `id` of it. */
  async function toPrompt(id: "positive" | "negative" = "positive") {
    panels.showSide(true);
    await tick();
    (fields.element(id) ?? form.prompt)?.focus();
  }

  async function reuse(gacha: Gacha) {
    panels.showSide(true);
    await tick();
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

  /** The menu open on a picture, one at a time: where it was asked for, what it lists, and the
   * cell it was asked on, where the keys go back. */
  let menu = $state.raw<{
    at: Point;
    choices: Choice[];
    cell: HTMLElement;
    region: Region;
    id: number;
  } | null>(null);

  /** Opens `choices` as the menu of the picture `id` of `region` for what `event` asked on its
   * cell, unless that leaves the menu to the browser or is no asking for one. */
  function askMenu(
    event: MouseEvent | KeyboardEvent,
    region: Region,
    id: number,
    choices: () => Choice[],
  ) {
    const cell = event.currentTarget as HTMLElement;
    const at = menuPoint(event, () => cell.getBoundingClientRect());
    if (at === null) {
      return;
    }
    event.preventDefault();
    menu = { at, choices: choices(), cell, region, id };
  }

  /** Closes the menu; `back` puts the keys on the cell it was asked on, or once that is gone,
   * where [`backTo`] finds them a place. */
  function closeMenu(back: boolean) {
    const was = menu;
    if (was === null) {
      return;
    }
    menu = null;
    if (!back) {
      return;
    }
    if (was.cell.isConnected) {
      // where it is, which the page may have been scrolled away from
      was.cell.focus({ preventScroll: true });
    } else {
      void backTo(was.region, was.id);
    }
  }

  /** Puts the keys on the cell of `id` in `region`; once it is gone, on the cell the keys act
   * on there, else on the place of the screen. */
  async function backTo(region: Region, id: number) {
    await tick();
    const cell = cellOf(region, id);
    if (cell === null) {
      placeKeys();
    } else {
      cell.focus();
    }
  }

  /** Saves finished picture `id`, as a link to it would. */
  function save(id: number) {
    const link = document.createElement("a");
    link.href = finalPicture(id);
    link.download = `image-desk-${id}.png`;
    link.click();
  }

  /** What the menu of candidate `id` lists. */
  function candidateMenu(id: number): Choice[] {
    const found = feed.find(id);
    if (found === null) {
      return [];
    }
    const candidate = found.gacha.candidates[found.index];
    // its finished picture, where the menu lists what is done with one
    const final = candidate.final?.id ?? 0;
    return candidateChoices(candidate, {
      open: () => openCandidate(id),
      askFinal: () => finalOf(id),
      openFinal: () => finalOf(id),
      cancelFinal: () => void feed.attempt(() => feed.cancelFinal(final)),
      reuse: () => void reuse(found.gacha),
      save: () => save(final),
    });
  }

  /** Finished picture IDs whose menu-triggered deletion request is currently in flight. */
  const deletingFinals = new Set<number>();

  /** Status banner for background 360-degree turnaround jobs or pose start errors. */
  let auxNotice = $state<{
    text: string;
    failed?: boolean;
    linkToPoses?: boolean;
    linkToTurnarounds?: boolean;
  } | null>(null);

  const activeToast = $derived.by(() => {
    if (auxNotice !== null) {
      return {
        source: "aux" as const,
        text: auxNotice.text,
        failed: auxNotice.failed === true,
        linkToPoses: auxNotice.linkToPoses === true,
        linkToTurnarounds: auxNotice.linkToTurnarounds === true,
      };
    }
    if (poseExtract.notice !== null && router.screen !== "poses") {
      return {
        source: "pose" as const,
        text: poseExtract.notice.text,
        failed: poseExtract.notice.failed,
        linkToPoses: poseExtract.notice.linkToPoses === true,
        linkToTurnarounds: false,
      };
    }
    return null;
  });

  function dismissToast() {
    if (activeToast?.source === "aux") {
      auxNotice = null;
    } else if (activeToast?.source === "pose") {
      poseExtract.dismiss();
    }
  }

  async function startPoseExtract(pictureId: number) {
    auxNotice = null;
    try {
      const job = await extractPoseFromPicture(pictureId);
      poseExtract.track(job, { linkToPoses: true });
    } catch (error) {
      auxNotice = {
        text: `3D ポーズ抽出を開始できませんでした: ${error instanceof Error ? error.message : String(error)}`,
        failed: true,
      };
    }
  }

  let turnaroundAsk = $state<{
    pictureId: number;
    frameCount: number | null;
    cutout: boolean;
    runVggt: boolean;
    seed: number | null;
    error: string | null;
    submitting: boolean;
  } | null>(null);

  const ben3Available = $derived(
    models.tools.some((t) => t.kind === "ben3" && t.available),
  );
  const vggtAvailable = $derived(
    models.tools.some((t) => t.kind === "vggt-geometry" && t.available),
  );

  function openTurnaroundDialog(pictureId: number) {
    auxNotice = null;
    turnaroundAsk = {
      pictureId,
      frameCount: 12,
      cutout: false,
      runVggt: false,
      seed: null,
      error: null,
      submitting: false,
    };
  }

  async function submitTurnaround(event: Event) {
    event.preventDefault();
    if (turnaroundAsk === null || turnaroundAsk.submitting) return;
    const fc = turnaroundAsk.frameCount;
    if (fc === null || !Number.isInteger(fc) || fc < 8 || fc > 16) {
      turnaroundAsk.error = "切り出しフレーム数は 8〜16 の整数にしてください";
      return;
    }
    const seed = turnaroundAsk.seed;
    if (
      seed !== null &&
      (!Number.isInteger(seed) || seed < 0 || seed > SEED_MAX)
    ) {
      turnaroundAsk.error = `seed は 0〜${SEED_MAX} の整数にしてください`;
      return;
    }
    const req = { ...turnaroundAsk, error: null, submitting: true };
    turnaroundAsk = req;
    auxNotice = null;
    try {
      const job = await createTurnaround({
        picture: req.pictureId,
        frame_count: fc,
        cutout: req.cutout && ben3Available,
        run_vggt: req.runVggt && vggtAvailable,
        ...(seed === null ? {} : { seed }),
      });
      edit.turnaroundBump += 1;
      turnaroundAsk = null;
      auxNotice = {
        text: `画像 #${req.pictureId} の 360 度ターンアラウンドを開始しました（#${job.id}・${fc}フレーム${req.runVggt && vggtAvailable ? "・VGGT 自動実行" : ""}）。`,
        linkToTurnarounds: true,
      };
    } catch (error) {
      turnaroundAsk = {
        ...req,
        submitting: false,
        error: `ターンアラウンドを開始できませんでした: ${error instanceof Error ? error.message : String(error)}`,
      };
    }
  }

  /** What the menu of the finished picture `final` lists, among the shelf's or the album's.
   * It does each thing with that picture alone, whatever is chosen there. */
  function finalMenu(final: Final, region: "finals" | "album"): Choice[] {
    const id = final.id;
    return finalChoices(
      final,
      region === "album" ? "album" : "shelf",
      {
        tools: models.tools,
        sending: working.sending,
        inpaint: models.inpaint,
        img2img: models.list.some(
          (one) => one.family === "sdxl" && one.available,
        ),
      },
      {
        open: () => openFinal(id, region),
        relay: () => relay(id, false),
        inpaint: () => void inpaint(final),
        img2img: () => void openImg2Img(final),
        album: () =>
          void album.toggle(id, region === "album" || final.album === true),
        label: () => labeling.open([id]),
        bundle: () => bundling.add([id], "menu"),
        tool: (work) => void working.ask(work, [id], "menu"),
        extractPose: () => void startPoseExtract(id),
        turnaround: () => openTurnaroundDialog(id),
        apply: () => applying.open([id], "menu"),
        save: () => save(id),
        cancel: () => void feed.attempt(() => feed.cancelFinal(id)),
        remove: () => void removeFinal(id, region),
      },
    );
  }

  /** Asks for the menu of the finished picture `final` of the shelf. */
  function askFinalMenu(event: MouseEvent | KeyboardEvent, final: Final) {
    askMenu(event, "finals", final.id, () => finalMenu(final, "finals"));
  }

  /** Deletes finished picture `id` immediately without confirmation and restores grid focus. */
  async function removeFinal(id: number, region: Region) {
    if (deletingFinals.has(id)) {
      return;
    }
    deletingFinals.add(id);
    try {
      if (await feed.attempt(() => feed.removeFinal(id))) {
        // a picture gone from the shelf is no picture of the edit or selection either
        edit.forget(id);
        selection.forget(id);
      }
    } finally {
      deletingFinals.delete(id);
    }
    if (
      document.querySelector('[aria-modal="true"], [role="menu"]') === null &&
      (document.activeElement === null ||
        document.activeElement === document.body ||
        !document.activeElement.isConnected ||
        document.activeElement.closest(`[data-region="${region}"]`) !== null)
    ) {
      await backTo(region, id);
    }
  }

  // what the menu of a picture told goes with the pictures it was told among
  $effect(() => {
    void router.screen;
    void view;
    untrack(() => {
      feed.failure = null;
      for (const told of [applying, working, bundling]) {
        if (told.told?.from === "menu") {
          told.told = null;
        }
      }
    });
  });

  /** How many cells a row of `grid` holds, as it is laid out. */
  function columns(grid: Element): number {
    const cells = [...grid.querySelectorAll("[data-cell]")];
    const top = cells[0]?.getBoundingClientRect().top;
    return cells.filter(
      (cell) => Math.abs(cell.getBoundingClientRect().top - (top ?? 0)) < 1,
    ).length;
  }

  /** Puts the keys on the cell `way` of `cell`, among the grids down the page: the candidates
   * of each gacha, or the finished pictures. */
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
      "[data-band] button",
    ]) {
      // what is put away takes no keys
      const found = [...document.querySelectorAll<HTMLElement>(place)].find(
        (one) => one.closest("[hidden]") === null,
      );
      if (found !== undefined) {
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
    // the menu of a picture answers its own keys
    if (menu !== null) {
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
    if (
      onDesk(router.screen) &&
      action(event, editable(target) ? "field" : "list") === "tags"
    ) {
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
        const grid = activeGrid();
        void focusCell(grid.region, grid.id);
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
          const grid = activeGrid();
          void focusCell(grid.region, grid.id);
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
        if (onDesk(router.screen)) {
          // the prompt of the desk shown: the gachas' or the instruction of the edits
          event.preventDefault();
          void toPrompt();
        }
        return;
      case "relay":
        if (picture !== null) {
          event.preventDefault();
          relay(picture, false);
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
    if (
      !panels.tags &&
      router.screen === "edit" &&
      edit.mode !== "instruction" &&
      edit.mode !== "img2img"
    ) {
      return;
    }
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

  /** Opens the history over the current screen without navigating away until an entry is restored. */
  function openHistory() {
    if (panels.history) {
      document.getElementById("history-search")?.focus();
      return;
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
    void tick().then(() => {
      if (to?.isConnected) {
        to.focus();
      } else if (form.prompt?.isConnected) {
        form.prompt.focus();
      } else {
        placeKeys();
      }
    });
  }

  async function recall(entry: HistoryEntry, whole: boolean) {
    panels.history = false;
    beforeHistory = null;
    const entryModel = models.list.find((one) => one.id === entry.model);
    const isImg2Img =
      entry.masked === false ||
      (entry.kind === "edit" &&
        entry.masked !== true &&
        entryModel !== undefined &&
        !editsPictures(entryModel));
    if (isImg2Img) {
      const sourceId = entry.inputs?.[0];
      if (sourceId !== undefined) {
        const source =
          feed.finals.find((one) => one.id === sourceId) ??
          (await fetchFinal(sourceId).catch(() => null));
        if (source !== null && source.state === "done") {
          img2imgPicture = null;
          await tick();
          await openImg2Img(source, {
            model: entry.model,
            positive: entry.positive,
            negative: entry.negative,
            denoise: entry.strength,
            width: entry.width,
            height: entry.height,
            count: Math.min(16, Math.max(1, entry.count)),
            controlnets: entry.controlnets,
          });
          return;
        }
      }
      // Source picture is gone or absent: restore into GachaForm with SDXL settings intact,
      // never into EditForm (which drops negative prompt, SDXL model, and dimensions).
      if (router.screen !== "gacha") {
        go("gacha");
      }
      panels.showSide(true);
      await tick();
      form.recall(entry, true);
      return;
    }
    // Masked inpaint history entries also belong to SDXL, never EditForm.
    if (entry.masked === true) {
      if (router.screen !== "gacha") {
        go("gacha");
      }
      panels.showSide(true);
      await tick();
      form.recall(entry, whole);
      return;
    }
    // an edit comes back on the edits, a gacha's prompts on the gachas
    const to = entry.kind === "edit" ? "edit" : "gacha";
    if (router.screen !== to) {
      go(to);
    }
    panels.showSide(true);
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
    void toPrompt(from);
  }

  // the panel at the bottom of a narrow window keeps what the keys bring into view above it
  $effect(() => {
    document.documentElement.classList.toggle(
      "sheet-open",
      panels.tags && onDesk(router.screen),
    );
  });

  // the panel is of the desks
  $effect(() => {
    if (!onDesk(router.screen)) {
      panels.tags = false;
    }
  });

  /** Opens the list of the keys; once it closes, the keys go back to `back`, else to what
   * held them. */
  function openKeys(all = false, back?: HTMLElement) {
    beforeKeys =
      back ??
      (document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null);
    keysAll = all;
    keysOpen = true;
  }

  function closeKeys() {
    keysOpen = false;
    keysAll = false;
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

{#snippet status()}
  <Status {activity} {standing} />
{/snippet}

<Nav
  current={router.screen}
  onopen={open}
  onhome={home}
  inbox={feed.inbox}
  wide={viewport.wide}
  {status}
/>

<div class="frame" data-thumbs={thumbs.size}>
  {#if barDesk !== null || (viewport.wide && (shownDesk !== null || activity !== null || standing.length > 0))}
    <ContextBar desk={barDesk} wide={viewport.wide} {status} />
  {/if}
  <main
    class="content desk"
    class:gacha={onDesk(router.screen)}
    class:across={router.screen === "shelf" ||
      router.screen === "album" ||
      router.screen === "poses" ||
      router.screen === "models3d"}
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
      <Settings onhistory={openHistory} onkeys={() => openKeys(true)} />
    {:else if router.screen === "sets"}
      <SetsScreen />
    {:else if router.screen === "loras"}
      <LorasScreen />
    {:else if router.screen === "characters"}
      <CharactersScreen />
    {:else if router.screen === "poses"}
      <PosesScreen />
    {:else if router.screen === "models3d"}
      <Models3dScreen />
    {:else if router.screen === "templates"}
      <TemplatesScreen onopen={(id) => openFinal(id, "runs")} />
    {:else if router.screen === "album"}
      <AlbumScreen
        onopen={(id) => openFinal(id, "album")}
        onmenu={(event, picture) =>
          askMenu(event, "album", picture.id, () =>
            finalMenu(picture, "album"),
          )}
      />
    {:else if router.screen === "inbox"}
      <InboxScreen />
    {:else if router.screen === "shelf"}
      <ShelfScreen onopen={(id) => openFinal(id)} onmenu={askFinalMenu} />
    {:else}
      <!-- put away, the form keeps what is being filled in -->
      <aside class="side" id="side" hidden={!panels.sideShown}>
        {#if router.screen === "edit"}
          <EditForm oninpaint={(id) => void inpaint(id)} />
        {:else}
          <GachaForm />
        {/if}
      </aside>
      <!-- in a wide window the words by their categories take the place of the pictures, which
      stay as they were for when the words close -->
      <div
        class="pictures"
        id="pictures"
        role="tabpanel"
        aria-labelledby="tab-{view}"
        hidden={viewport.wide && panels.tags}
      >
        {#if router.screen === "edit" && edit.mode === "turnaround"}
          <TurnaroundPanel />
        {/if}
        {#if view === "shelf"}
          <FinalList onopen={(id) => openFinal(id)} onmenu={askFinalMenu} />
        {:else}
          <GachaFeed
            {now}
            onopen={openCandidate}
            onreuse={(gacha) => void reuse(gacha)}
            onfinal={finalOf}
            onmenu={(event, id) =>
              askMenu(event, "candidates", id, () => candidateMenu(id))}
          />
        {/if}
      </div>
      {#if panels.tags}
        <TagBrowser />
      {/if}
    {/if}
  </main>
</div>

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
    onimg2img={(final) => void openImg2Img(final)}
    onbundle={(id) => bundling.add([id], "viewer")}
    onextractpose={(id) => void startPoseExtract(id)}
    onturnaround={(id) => openTurnaroundDialog(id)}
  />
{/if}

{#if turnaroundAsk !== null}
  <Modal
    title="360度ターンアラウンドの設定"
    onclose={() => (turnaroundAsk = null)}
  >
    <form
      id="turnaround-form"
      class="turnaround-form"
      onsubmit={(e) => void submitTurnaround(e)}
    >
      <p class="turnaround-lead">
        画像 #{turnaroundAsk.pictureId} から 360 度ターンアラウンドを作成します。
      </p>
      <div class="turnaround-field">
        <label class="label" for="turnaround-frames">
          切り出しフレーム数（8〜16）
        </label>
        <input
          id="turnaround-frames"
          type="number"
          min="8"
          max="16"
          step="1"
          data-autofocus
          bind:value={turnaroundAsk.frameCount}
        />
      </div>
      <div class="turnaround-field">
        <label class="label" for="turnaround-seed">seed</label>
        <input
          id="turnaround-seed"
          type="number"
          min="0"
          max={SEED_MAX}
          step="1"
          placeholder="自動"
          bind:value={turnaroundAsk.seed}
        />
      </div>
      {#if turnaroundAsk.error !== null}
        <p class="turnaround-error" role="alert">{turnaroundAsk.error}</p>
      {/if}
      <label class="turnaround-check" class:disabled={!ben3Available}>
        <input
          type="checkbox"
          disabled={!ben3Available}
          bind:checked={turnaroundAsk.cutout}
        />
        <span>
          BEN3 で事前に背景を切り抜く
          {#if !ben3Available}
            <small>（BEN3 未導入）</small>
          {/if}
        </span>
      </label>
      <label class="turnaround-check" class:disabled={!vggtAvailable}>
        <input
          type="checkbox"
          disabled={!vggtAvailable}
          bind:checked={turnaroundAsk.runVggt}
        />
        <span>
          完了後に VGGT カメラ推定を自動実行する
          {#if !vggtAvailable}
            <small>（VGGT 未導入）</small>
          {/if}
        </span>
      </label>
    </form>

    {#snippet footer()}
      <button type="button" class="btn" onclick={() => (turnaroundAsk = null)}>
        キャンセル
      </button>
      <button
        type="submit"
        form="turnaround-form"
        class="btn primary"
        data-submit-turnaround
        disabled={turnaroundAsk?.submitting === true}
        aria-busy={turnaroundAsk?.submitting === true}
      >
        {#if turnaroundAsk?.submitting === true}
          <span class="spinner" aria-hidden="true"></span>
        {/if}
        {turnaroundAsk?.submitting === true ? "開始中…" : "作成を開始"}
      </button>
    {/snippet}
  </Modal>
{/if}

{#if activeToast !== null}
  <div
    class="aux-toast"
    class:failed={activeToast.failed}
    role={activeToast.failed ? "alert" : "status"}
  >
    <span>{activeToast.text}</span>
    {#if activeToast.linkToTurnarounds}
      <button
        type="button"
        class="btn compact"
        onclick={() => {
          dismissToast();
          closeViewer();
          edit.setMode("turnaround");
          go("edit");
        }}
      >
        360°回転を見る
      </button>
    {/if}
    {#if activeToast.linkToPoses}
      <button
        type="button"
        class="btn compact"
        onclick={() => {
          dismissToast();
          closeViewer();
          go("poses");
        }}
      >
        ポーズ管理を開く
      </button>
    {/if}
    <button
      type="button"
      class="icon-btn"
      aria-label="通知を閉じる"
      title="通知を閉じる"
      onclick={dismissToast}
    >
      <Icon name="x" />
    </button>
  </div>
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

{#if img2imgPicture !== null}
  <Img2ImgDialog
    picture={img2imgPicture}
    initial={img2imgInitial}
    onclose={closeImg2Img}
  />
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

{#if menu !== null}
  {#key menu}
    <ContextMenu
      label="絵の操作"
      at={menu.at}
      choices={menu.choices}
      onclose={closeMenu}
    />
  {/key}
{/if}

{#if dragged > 0}
  <div class="drop" role="status">
    <p>ここに落とすと棚に取り込みます（PNG・JPEG・WebP）</p>
  </div>
{/if}

{#if keysOpen}
  <KeysModal screen={router.screen} all={keysAll} onclose={closeKeys} />
{/if}

<style lang="sass">
  // beside the rail of a wide window
  @media (min-width: 1024px)
    .frame
      margin-left: var(--rail-w)

  .desk
    display: flex
    flex-direction: column
    gap: var(--sp-5)

  .side, .pictures
    display: flex
    flex-direction: column
    gap: var(--sp-5)
    min-width: 0

  @media (max-width: 1023px)
    .desk.gacha
      gap: var(--sp-4)
      padding-top: var(--sp-3)

  // wide windows hold the form in a panel beside the pictures: as high as the window under
  // the bar, what is filled in scrolling within it; put away, the pictures take its place
  @media (min-width: 1024px)
    .desk.gacha[data-state="ready"]
      flex-direction: row
      align-items: flex-start
      gap: 0
      max-width: none
      margin: 0
      padding: 0

    .side
      position: sticky
      top: var(--bar-h)
      flex: none
      width: var(--side-w)
      height: calc(100dvh - var(--bar-h))
      border-right: 1px solid var(--c-border)
      background: var(--c-wash-base)

    .pictures
      flex: 1
      padding: var(--sp-4)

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

  .aux-toast
    position: fixed
    bottom: var(--sp-4)
    right: var(--sp-4)
    z-index: 40
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    max-width: calc(100vw - 2 * var(--sp-4))
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)

    &.failed
      border-color: var(--c-danger)
      color: var(--c-danger)

  .turnaround-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .turnaround-lead
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .turnaround-error
    margin: 0
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .turnaround-field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    font-size: var(--fs-sm)

    input[type="number"]
      min-height: 44px
      padding: var(--sp-2) var(--sp-3)
      border: 1px solid var(--c-border-strong)
      border-radius: var(--radius-sm)
      background: var(--c-input)
      color: var(--c-on-surface)
      font: inherit

  .turnaround-check
    display: flex
    align-items: center
    gap: var(--sp-2)
    font-size: var(--fs-sm)

    &.disabled
      opacity: 0.6

  // a narrow window lets the end of the page come above the panel at the bottom
  @media (max-width: 1023px)
    .desk.gacha.beside
      padding-bottom: calc(var(--sheet-h) + var(--sp-4))
</style>
