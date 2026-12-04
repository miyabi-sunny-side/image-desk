// The labels of the album, told in one place: those offered as a name is typed, the one of a
// name, and those a few pictures bear.
import type { Label } from "./api";

/** How many labels are offered at once. */
const OFFERED = 8;

/** A name as names of labels are told apart: neither by case nor by spaces and `_`. */
function folded(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/[\s_]+/g, "_");
}

/** The labels whose name or reading holds `typed`, those that begin with it first. */
export function matching(labels: readonly Label[], typed: string): Label[] {
  const word = typed.trim().toLowerCase();
  if (word === "") {
    return [];
  }
  const holds = (label: Label) =>
    [label.name.toLowerCase(), label.reading ?? ""].some((one) =>
      one.includes(word),
    );
  const begins = (label: Label) =>
    [label.name.toLowerCase(), label.reading ?? ""].some((one) =>
      one.startsWith(word),
    );
  const found = labels.filter(holds);
  return [
    ...found.filter(begins),
    ...found.filter((one) => !begins(one)),
  ].slice(0, OFFERED);
}

/** The label named `name`, as names are told apart, if there is one. */
export function named(labels: readonly Label[], name: string): Label | null {
  const wanted = folded(name);
  return labels.find((label) => folded(label.name) === wanted) ?? null;
}

/** The labels `pictures` bear, each once with how many bear it, the most first. */
export function borne(
  pictures: readonly { labels: readonly { id: number; name: string }[] }[],
): { id: number; name: string; count: number }[] {
  const counted = new Map<
    number,
    { id: number; name: string; count: number }
  >();
  for (const picture of pictures) {
    for (const label of picture.labels) {
      const known = counted.get(label.id);
      counted.set(label.id, {
        id: label.id,
        name: label.name,
        count: (known?.count ?? 0) + 1,
      });
    }
  }
  return [...counted.values()].sort((a, b) => b.count - a.count);
}
