// Pictures handed on to video-desk, told in one place: the label they go under, what came of
// each, and why one did not go, in short Japanese.

/** A label of video-desk, as it names it. */
export interface Label {
  id: string;
  name: string;
}

/** How one picture was handed on. */
export interface Sent {
  picture: number;
  asset?: string;
  existed: boolean;
  error?: string;
}

/** The label to hand on under: the one `kept` from last time while video-desk has it, else its
 * first. */
export function chosenLabel(
  labels: readonly Label[],
  kept: string | null,
): string | null {
  return labels.find((label) => label.id === kept)?.id ?? labels[0]?.id ?? null;
}

/** Why video-desk or the desk refused, `told` as the desk says it: in short Japanese where it is
 * known, else as it came. */
export function reason(told: string): string {
  if (told === "video-desk cannot be reached") {
    return "video-desk に届きません";
  }
  const slow = /^video-desk did not answer in (\d+) seconds/.exec(told);
  if (slow !== null) {
    return `video-desk が${slow[1]}秒答えません`;
  }
  const refused = /^video-desk answered HTTP (\d+)(?: \((\w+)\))?$/.exec(told);
  if (refused !== null) {
    return `video-desk が HTTP ${refused[1]} で断りました${refused[2] === undefined ? "" : `（${refused[2]}）`}`;
  }
  if (told === "label: video-desk has no such label") {
    return "video-desk にそのラベルがありません";
  }
  if (/^no picture \d+/.test(told)) {
    return "棚にありません";
  }
  if (/^the picture of \d+ is not drawn/.test(told)) {
    return "まだ描けていません";
  }
  return told;
}

/** What came of one picture handed on. */
export function outcome(sent: Sent): { text: string; failed: boolean } {
  if (sent.error !== undefined) {
    return { text: `送れませんでした: ${reason(sent.error)}`, failed: true };
  }
  return {
    text: sent.existed ? "既にありました（ラベルを足しました）" : "入りました",
    failed: false,
  };
}

/** What came of them all, the failures apart. */
export function summary(sent: readonly Sent[]): string {
  const failed = sent.filter((one) => one.error !== undefined).length;
  const existed = sent.filter(
    (one) => one.error === undefined && one.existed,
  ).length;
  const fresh = sent.length - failed - existed;
  const kept = [
    ...(fresh > 0 ? [`${fresh}枚が入り`] : []),
    ...(existed > 0 ? [`${existed}枚は既にあり`] : []),
  ];
  const went = kept.length === 0 ? "" : `${kept.join("、")}ました`;
  const lost = failed > 0 ? `${failed}枚は送れませんでした` : "";
  const whole = [went, lost].filter((part) => part !== "").join("。");
  return kept.length + (failed > 0 ? 1 : 0) > 1
    ? `${sent.length}枚中、${whole}`
    : whole;
}
