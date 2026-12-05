// The tools that do one thing with a picture of the shelf (twice as large, its background cut
// out), and the holds of the queue, told in one place.
import type { Tool, ToolWork } from "./api";

/** What each work is called: as it is asked for, and as what it made is told. */
export const WORKS: Record<
  ToolWork,
  { ask: string; made: string; mark: string }
> = {
  upscale: { ask: "2倍化", made: "2倍化", mark: "2倍" },
  cutout: { ask: "背景を切り抜く", made: "背景の切り抜き", mark: "切り抜き" },
};

/** The tool to do `work` with: the first that does it and can be run, else the first that
 * does it, to tell why it cannot. */
export function toolFor(tools: readonly Tool[], work: ToolWork): Tool | null {
  const doing = tools.filter((tool) => tool.does === work);
  return doing.find((tool) => tool.available) ?? doing[0] ?? null;
}

/** Finds a catalog tool by its `kind` (e.g. `sam-3d-body`, `minimini-h3-turnaround`,
 * `vggt-geometry`), preferring one that is available. */
export function toolByKind(tools: readonly Tool[], kind: string): Tool | null {
  const matching = tools.filter((tool) => tool.kind === kind);
  return matching.find((tool) => tool.available) ?? matching[0] ?? null;
}

/** Returns `null` when a tool of `kind` is available, or a short Japanese guidance message
 * explaining that the required model/nodes must be installed. */
export function toolUnavailableReason(
  tools: readonly Tool[],
  kind: string,
): string | null {
  const tool = toolByKind(tools, kind);
  if (tool !== null && tool.available) {
    return null;
  }
  return "必要なモデル・ノードを導入してください";
}

/** Why `tool` cannot be run, if it cannot: the nodes ComfyUI lacks, the files it lacks. */
export function unusable(tool: Tool | null): string | null {
  if (tool === null) {
    return "道具がありません";
  }
  if (tool.available) {
    return null;
  }
  const why = [
    ...(tool.nodes ? [] : ["ComfyUIにノードがありません"]),
    ...(tool.missing.length === 0
      ? []
      : [`ファイルが足りません: ${tool.missing.join("、")}`]),
  ];
  return why.length === 0 ? "使えません" : why.join("。");
}

/** Until when a hold lasts, `until` in seconds (null until it is lifted), told at `now`. */
export function untilText(until: number | null, now: number): string {
  if (until === null) {
    return "解除するまで";
  }
  const at = new Date(until * 1000);
  const clock = `${at.getHours()}:${String(at.getMinutes()).padStart(2, "0")}`;
  const left = Math.max(1, Math.ceil((until * 1000 - now) / 60_000));
  const hours = Math.floor(left / 60);
  const minutes = left % 60;
  const span =
    hours === 0
      ? `${minutes}分`
      : `${hours}時間${minutes === 0 ? "" : `${minutes}分`}`;
  return `${clock}まで（あと${span}）`;
}
