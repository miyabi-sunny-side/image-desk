// What is done with a picture, as the menus list it: the choices the viewer of a finished
// picture and the bar of the pictures chosen share, and the menus that open on a candidate and
// on a finished picture. Each choice is told what to do; nothing is done here.
import type { Choice } from "./actionMenu";
import type { Candidate, Final, Tool, ToolWork } from "./api";
import { toolFor, toolUnavailableReason, unusable, WORKS } from "./tools";

/** Hands the picture on to an edit. */
export function relayChoice(run: () => void): Choice {
  return { label: "加工へ渡す", mark: "data-relay", run };
}

/** Reason shown when ComfyUI lacks the nodes needed for inpainting. */
export const INPAINT_UNAVAILABLE = "ComfyUIに描き直しのノードがありません";

/** Draws a part of the picture again; `why` it cannot be, when it cannot. */
export function inpaintChoice(
  run: () => void,
  why: string | null = null,
): Choice {
  return { label: "一部を描き直す", mark: "data-inpaint", run, why };
}

/** Redraws the whole picture with SDXL img2img; `why` it cannot be, when it cannot. */
export function img2imgChoice(
  run: () => void,
  why: string | null = null,
): Choice {
  return { label: "差分を作る (img2img)", mark: "data-img2img", run, why };
}

/** Extracts a 3D pose from the picture with SAM 3D Body. */
export function extractPoseChoice(
  run: () => void,
  why: string | null = null,
): Choice {
  return {
    label: "3D ポーズを抽出 (SAM 3D Body)",
    mark: "data-extract-pose",
    run,
    why,
  };
}

/** Generates a 360-degree turnaround (+ optional VGGT) from the picture. */
export function turnaroundChoice(
  run: () => void,
  why: string | null = null,
): Choice {
  return {
    label: "360 度ターンアラウンドを作成",
    mark: "data-turnaround",
    run,
    why,
  };
}

/** What the tools do with pictures, `run` told which work: one that cannot be run stays, with
 * why (`none` first, what is missing to do anything; then that one is being asked). Nothing
 * where the desk has no tool. */
export function toolChoices(
  tools: readonly Tool[],
  sending: boolean,
  run: (work: ToolWork) => void,
  none: string | null = null,
): Choice[] {
  if (tools.length === 0) {
    return [];
  }
  return (["upscale", "cutout"] as const).map((does) => ({
    label: WORKS[does].ask,
    mark: `data-${does}`,
    run: () => run(does),
    why: none ?? (sending ? "頼んでいます…" : unusable(toolFor(tools, does))),
  }));
}

/** Applies a template or runs a flow; `why` it cannot be, when it cannot. */
export function applyChoice(
  run: () => void,
  why: string | null = null,
): Choice {
  return { label: "型・流れを当てる…", mark: "data-apply", run, why };
}

/** Puts labels on and takes them off. */
export function labelChoice(run: () => void): Choice {
  return { label: "ラベル…", mark: "data-label", run };
}

/** Adds to a character; `why` it cannot be, when it cannot. */
export function bundleChoice(
  run: () => void,
  mark = "data-bundle",
  why: string | null = null,
): Choice {
  return { label: "キャラクターへ足す", mark, run, why };
}

/** `groups` in one list, those that hold nothing left out: each but the first begins apart
 * from the one before it. */
function grouped(groups: Choice[][]): Choice[] {
  return groups
    .filter((group) => group.length > 0)
    .flatMap((group, at) =>
      group.map((choice, index) =>
        at > 0 && index === 0 ? { ...choice, apart: true } : choice,
      ),
    );
}

/** What the menu of a finished picture does. */
export interface FinalDoes {
  open: () => void;
  relay: () => void;
  inpaint: () => void;
  img2img?: () => void;
  /** Puts it in the album, or takes it out. */
  album: () => void;
  label: () => void;
  bundle: () => void;
  tool: (work: ToolWork) => void;
  extractPose?: () => void;
  turnaround?: () => void;
  apply: () => void;
  save: () => void;
  cancel: () => void;
  remove: () => void;
}

/** What the desk can do with a finished picture now. */
export interface Can {
  tools: readonly Tool[];
  /** Whether a tool is being asked. */
  sending: boolean;
  /** Whether ComfyUI has the nodes an inpaint is drawn with. */
  inpaint: boolean;
  /** Whether an available SDXL model exists for img2img. */
  img2img?: boolean;
}

/** The menu of the finished picture `final`, opened on the shelf or in the album: looking at
 * it and making another of it; keeping it; the tools; then saving it and what ends it, each
 * group apart. Only what can be done with it as it stands: one still to be drawn is cancelled
 * in the place where one drawn is deleted. One the album keeps is not deleted, and says so. */
export function finalChoices(
  final: Final,
  where: "shelf" | "album",
  can: Can,
  does: FinalDoes,
): Choice[] {
  const drawn = final.state === "done";
  const kept = where === "album" || final.album === true;
  return grouped([
    [
      { label: "拡大", mark: "data-enlarge", run: does.open },
      ...(drawn
        ? [
            { ...relayChoice(does.relay), key: "a" },
            inpaintChoice(
              does.inpaint,
              can.inpaint ? null : INPAINT_UNAVAILABLE,
            ),
            ...(does.img2img === undefined
              ? []
              : [
                  img2imgChoice(
                    does.img2img,
                    can.img2img === false
                      ? "使えるSDXLモデルがありません"
                      : null,
                  ),
                ]),
          ]
        : []),
    ],
    drawn
      ? [
          {
            label: kept ? "アルバムから外す" : "アルバムに入れる",
            mark: "data-album-toggle",
            run: does.album,
            key: "s",
          },
          { ...labelChoice(does.label), key: "Shift+L" },
          bundleChoice(does.bundle),
        ]
      : [],
    drawn
      ? [
          ...toolChoices(can.tools, can.sending, does.tool),
          ...(can.tools.length > 0 && does.extractPose !== undefined
            ? [
                extractPoseChoice(
                  does.extractPose,
                  toolUnavailableReason(can.tools, "sam-3d-body"),
                ),
              ]
            : []),
          ...(can.tools.length > 0 && does.turnaround !== undefined
            ? [
                turnaroundChoice(
                  does.turnaround,
                  toolUnavailableReason(can.tools, "minimini-h3-turnaround"),
                ),
              ]
            : []),
          applyChoice(does.apply),
        ]
      : [],
    [
      ...(drawn ? [{ label: "保存", mark: "data-save", run: does.save }] : []),
      final.state === "waiting" || final.state === "running"
        ? {
            label: "取り消す",
            mark: "data-cancel-final",
            run: does.cancel,
            danger: true,
          }
        : {
            label: where === "album" ? "棚から削除" : "削除",
            mark: "data-delete-final",
            run: does.remove,
            danger: true,
            why: kept ? "アルバムから外すと削除できます" : null,
          },
    ],
  ]);
}

/** What the menu of a candidate does. */
export interface CandidateDoes {
  open: () => void;
  askFinal: () => void;
  openFinal: () => void;
  cancelFinal: () => void;
  /** Brings what its gacha was asked with back into the form. */
  reuse: () => void;
  /** Saves its finished picture. */
  save: () => void;
}

/** The menu of `candidate`: looking at it; its finished picture, in one place asked for,
 * cancelled while it is still to be drawn, or opened once it is; what its gacha was asked
 * with; and its finished picture saved, once there is one. */
export function candidateChoices(
  candidate: Candidate,
  does: CandidateDoes,
): Choice[] {
  const mark = candidate.final?.state ?? null;
  const final: Choice[] =
    candidate.state !== "done"
      ? []
      : mark === "done"
        ? [
            {
              label: "本番を開く",
              mark: "data-final-slot",
              run: does.openFinal,
              key: "f",
            },
          ]
        : mark === "waiting" || mark === "running"
          ? [
              {
                label: "本番を取り消す",
                mark: "data-final-slot",
                run: does.cancelFinal,
                danger: true,
              },
            ]
          : [
              {
                label: "本番出力",
                mark: "data-final-slot",
                run: does.askFinal,
                key: "f",
              },
            ];
  return [
    { label: "拡大", mark: "data-enlarge", run: does.open },
    ...final,
    { label: "条件を戻す", mark: "data-restore", run: does.reuse },
    ...(candidate.state === "done" && mark === "done"
      ? [{ label: "保存", mark: "data-save", run: does.save }]
      : []),
  ];
}
