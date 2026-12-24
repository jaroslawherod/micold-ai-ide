// A tool call and its result as one card (2296 FR-002, FR-003). Pure: results join their call by
// `tool_use_id`; the first call of an id owns the card, a repeated call of the same id joins it; a
// call with no result is running; a result with no call in the list is a card of its own, so nothing
// is hidden; a call with no result before a turn outcome will get none (`noResult`, 2487). The text of a call entry is `<name> <input JSON>` (spawnTree.ts).
import type { ContentEntry, PermissionPrompt } from "@micold/protocol";

/** One question of a question prompt, as the permission card and the AskUserQuestion card show it. */
export type PromptQuestion = Extract<PermissionPrompt["ask"], { kind: "question" }>["questions"][number];

/** `noResult`: the call has no result and its turn has ended, so none will come (2487). */
export type ToolStatus = "running" | "done" | "failed" | "noResult";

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
  // `entries` is one flow's list (the caller folds each run apart), so a turn outcome never ends another flow's call.
  const lastOutcome = entries.reduce((m, e) => (e.turn_end ? Math.max(m, e.seq) : m), -1);
  for (const card of cards.values()) {
    card.status = statusOf(card.calls, card.results);
    if (card.status === "running" && lastOutcome > card.seq) card.status = "noResult";
  }
  return items;
}

/** The questions of an AskUserQuestion call's text, or null when it is another call, cut or has none. */
export function parseQuestions(text: string): PromptQuestion[] | null {
  if (toolName(text) !== "AskUserQuestion") return null;
  let value: unknown;
  try {
    value = JSON.parse(text.slice(text.indexOf(" ") + 1));
  } catch {
    return null;
  }
  const list = (value as { questions?: unknown } | null)?.questions;
  if (!Array.isArray(list)) return null;
  const str = (v: unknown) => (typeof v === "string" ? v : "");
  const questions = list
    .filter((q): q is Record<string, unknown> => !!q && typeof q === "object" && str((q as Record<string, unknown>).question) !== "")
    .map((q) => ({
      text: str(q.question),
      header: str(q.header),
      multi_select: q.multiSelect === true,
      options: (Array.isArray(q.options) ? q.options : []).filter((o) => o && typeof o === "object" && str((o as Record<string, unknown>).label) !== "").map((o) => ({ label: str((o as Record<string, unknown>).label), description: str((o as Record<string, unknown>).description) })),
    }));
  return questions.length > 0 ? questions : null;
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
  const asked = parseQuestions(text);
  if (asked) return oneLine(asked[0]!.text);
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
