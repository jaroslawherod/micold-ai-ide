// A tool call and its result as one card (2296 FR-002, FR-003). Pure: results join their call by
// `tool_use_id`; the first call of an id owns the card, a repeated call of the same id joins it; a
// call with no result is running; a result with no call in the list is a card of its own, so nothing
// is hidden. The text of a call entry is `<name> <input JSON>` (spawnTree.ts).
import type { ContentEntry } from "@micold/protocol";

export type ToolStatus = "running" | "done" | "failed";

export interface ToolCardData {
  /** The call's id; null for a call that has none. */
  id: string | null;
  /** The owning call first, then any repeat of it; empty for a result with no call. */
  calls: ContentEntry[];
  /** The results naming the call, in order (a background run has two). */
  results: ContentEntry[];
  status: ToolStatus;
  /** The seq of its first entry, a stable key. */
  seq: number;
}

export type TranscriptItem = { type: "entry"; entry: ContentEntry } | { type: "card"; card: ToolCardData };

/** The call id of the first call entry of each id: it alone owns the call's prompts and card. */
export function firstCallIds(entries: readonly ContentEntry[]): (e: ContentEntry) => string | null {
  const first = new Map<string, number>();
  for (const e of entries) if (e.kind === "tool_call" && e.tool_use_id && !first.has(e.tool_use_id)) first.set(e.tool_use_id, e.seq);
  return (e) => (e.kind === "tool_call" && e.tool_use_id && first.get(e.tool_use_id) === e.seq ? e.tool_use_id : null);
}

function statusOf(calls: ContentEntry[], results: ContentEntry[]): ToolStatus {
  if (results.some((r) => r.is_error)) return "failed";
  return calls.length > 0 && results.length === 0 ? "running" : "done";
}

/** Folds `entries` into items: each tool call with its results is one card, other entries stay as they are. */
export function toolCards(entries: readonly ContentEntry[]): TranscriptItem[] {
  const owner = firstCallIds(entries);
  const cards = new Map<string, ToolCardData>();
  for (const e of entries) {
    const id = owner(e);
    if (id) cards.set(id, { id, calls: [e], results: [], status: "running", seq: e.seq });
  }
  const items: TranscriptItem[] = [];
  for (const e of entries) {
    const id = e.tool_use_id ?? null;
    const own = cards.get(id ?? "");
    if (e.kind === "tool_call") {
      if (id && owner(e)) items.push({ type: "card", card: cards.get(id)! });
      else if (own) own.calls.push(e);
      else items.push({ type: "card", card: { id, calls: [e], results: [], status: "running", seq: e.seq } });
    } else if (e.kind === "tool_result") {
      if (own) own.results.push(e);
      else items.push({ type: "card", card: { id, calls: [], results: [e], status: statusOf([], [e]), seq: e.seq } });
    } else items.push({ type: "entry", entry: e });
  }
  for (const card of cards.values()) card.status = statusOf(card.calls, card.results);
  return items;
}

const SUMMARY_KEYS = ["command", "file_path", "path", "pattern", "url", "query", "description", "prompt"];

/** The tool's name: the call text up to its first space, without a trailing colon. */
export function toolName(text: string): string {
  const space = text.indexOf(" ");
  return (space < 0 ? text : text.slice(0, space)).replace(/:$/, "");
}

/** A one-line summary of a call's input: the first well-known field of its JSON, else its first
 * string, else the text as written. */
export function inputSummary(text: string): string {
  const space = text.indexOf(" ");
  const rest = space < 0 ? "" : text.slice(space + 1).trim();
  let value: unknown = rest;
  try {
    value = JSON.parse(rest);
  } catch {
    // A cut or plain input: shown as written.
  }
  if (value && typeof value === "object") {
    const o = value as Record<string, unknown>;
    const field = SUMMARY_KEYS.map((k) => o[k]).find((v) => typeof v === "string" && v !== "") ?? Object.values(o).find((v) => typeof v === "string" && v !== "");
    if (typeof field === "string") return oneLine(field);
  }
  return oneLine(rest);
}

/** The first non-empty line of `text`, trimmed. */
export function oneLine(text: string): string {
  return text.split("\n").find((l) => l.trim() !== "")?.trim() ?? "";
}
