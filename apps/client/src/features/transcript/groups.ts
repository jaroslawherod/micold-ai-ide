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

/** The turn's closing status line carries the CLI's `result`, the text of the turn's last assistant
 * message (#2350): its text is emptied when it only repeats that message, so the message shows once,
 * formatted. The status line itself stays: it ends the turn and carries its usage. */
export function withoutEchoedResult(entries: readonly ContentEntry[]): ContentEntry[] {
  let last = "";
  return entries.map((e) => {
    if (e.kind === "text" && e.role === "assistant") last = e.text.trim();
    if (e.kind !== "status") return e;
    const echoed = last !== "" && e.text.trim() === last;
    last = "";
    return echoed ? { ...e, text: "" } : e;
  });
}
