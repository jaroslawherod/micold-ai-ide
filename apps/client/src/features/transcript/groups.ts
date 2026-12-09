// Runs of consecutive same-role items in the transcript (2296 FR-001). Pure: a run is one visual
// group; the assistant's group shows one avatar mark, on its first item only.
import type { ContentEntry } from "@micold/protocol";

export type Role = ContentEntry["role"];

export interface Group<T> {
  role: Role;
  items: T[];
}

/** Splits `items` into runs of consecutive items that have the same role, keeping their order. */
export function groupByRole<T>(items: readonly T[], roleOf: (item: T) => Role): Group<T>[] {
  const groups: Group<T>[] = [];
  for (const item of items) {
    const role = roleOf(item);
    const last = groups.at(-1);
    if (last && last.role === role) last.items.push(item);
    else groups.push({ role, items: [item] });
  }
  return groups;
}
