// The waiting messages of a session as the view reasons about them (#3001, data-model.md *In the client*).
// Pure: the shown hold, an edit from its start to its end, and a take-back whose answer may never come.
// Nothing is concluded from an input that is unknown or of a transcript that is not live.
import { ApiError, type ContentEntry, type HandedView, type QueuedView, type SessionInputView } from "@micold/protocol";
import type { MessageId } from "../../../i18n/catalog";
import { errorKeyOf } from "../../../platform/api/errors";
import { FALLBACK_COMMANDS, terminalOnlyOf, type SlashCommand } from "./commands";
import { toolCards } from "./toolCards";

const isRefusal = (err: unknown, reason: string): boolean => err instanceof ApiError && err.code === "refused" && err.reason === reason;

/** Whether the message was sent or removed before the request reached it. */
export const isGone = (err: unknown): boolean => isRefusal(err, "queue_gone");

const names = (entry: QueuedView): string[] => entry.pictures.map((p) => p.name);

/** `held`: Send queued releases it. `stopped`: only a message that starts the agent again does. */
export type Hold = "none" | "held" | "stopped";

export function holdOf(input: SessionInputView | null, live: boolean): Hold {
  if (!input || !live || input.queue.length === 0) return "none";
  if (input.turn.phase === "not_running") return "stopped";
  return input.hold ? "held" : "none";
}

// Send now (#3218, contracts/ui.md *Rows*). A daemon that does not report handed-over messages does not know it.

const sendsNow = (input: SessionInputView | null): input is SessionInputView => input?.handed != null && input.turn.phase !== "not_running";

/** Whether the message is a slash command while a turn is open: it goes only between turns. */
export const waitsForTurnEnd = (entry: QueuedView, input: SessionInputView | null): boolean => entry.between_turns === true && input?.turn.phase === "busy";

export const offersSendNow = (entry: QueuedView, input: SessionInputView | null): boolean =>
  sendsNow(input) && (input.turn.phase === "busy" || input.hold) && !waitsForTurnEnd(entry, input);

export const offersSendAll = (input: SessionInputView | null): boolean => sendsNow(input) && input.turn.phase === "busy" && input.queue.length > 1;

/**
 * Interrupt and send now, on a waiting or a handed-over message: with a turn open, and by a daemon that knows it.
 * Not on the message the turn was started for: the worker receives that one next.
 */
export const offersInterrupt = (input: SessionInputView | null, message: QueuedView | HandedView): boolean =>
  sendsNow(input) && input.interrupt_and_send === true && input.turn.phase === "busy" && !("when" in message && message.when === "next");

/** Whether a command of the main agent runs: a call of `main` has no result yet, and it is not a request that waits. */
export const commandRuns = (main: readonly ContentEntry[], asked: boolean): boolean =>
  !asked && toolCards(main).some((item) => item.type === "card" && item.card.status === "running");

function receivedWhen({ when }: HandedView, { turn }: SessionInputView, running: boolean): MessageId {
  if (when === "next" || turn.phase !== "busy" || turn.stop !== "none") return "queue.handed.next";
  if (when === "turn_end") return "queue.handed.turnEnd";
  return running ? "queue.handed.command" : "queue.handed.pause";
}

/** Handed-over messages in a row that are received at the same time, under one sentence. */
export interface HandedGroup {
  says: MessageId;
  messages: HandedView[];
}

export function handedGroups(input: SessionInputView | null, running: boolean): HandedGroup[] {
  const groups: HandedGroup[] = [];
  for (const message of input?.handed ?? []) {
    const says = receivedWhen(message, input!, running);
    const last = groups.at(-1);
    if (last?.says === says) last.messages.push(message);
    else groups.push({ says, messages: [message] });
  }
  return groups;
}

/** An edit of a waiting message: the form as typed, against the pictures it was opened with. */
export interface QueueEdit {
  entry: number;
  text: string;
  pictures: string[];
  /** Which of `pictures` stay, by index. */
  kept: boolean[];
  phase: "editing" | "saving" | "gone";
  /** Why the last save changed nothing. */
  failure: MessageId | null;
}

export function startEdit(entry: QueuedView): QueueEdit {
  const pictures = names(entry);
  return { entry: entry.id, text: entry.text, pictures, kept: pictures.map(() => true), phase: "editing", failure: null };
}

export const editRequest = ({ text, kept, pictures }: QueueEdit) => ({ text, keep: kept.flatMap((k, i) => (k ? [i] : [])), pictures: pictures.length });

/** Why the form cannot be saved as it is, or null. */
export function editBlock({ text, kept }: QueueEdit, rows: readonly SlashCommand[] = FALLBACK_COMMANDS): { why: "empty" } | { why: "terminal"; command: SlashCommand } | null {
  if (text.trim() === "" && !kept.includes(true)) return { why: "empty" };
  const command = terminalOnlyOf(rows, text);
  return command ? { why: "terminal", command } : null;
}

/** The edit as shown: gone once the queue is known not to hold its message. A save on its way answers that itself. */
export function shownEdit(edit: QueueEdit, input: SessionInputView | null, live: boolean): QueueEdit {
  if (edit.phase !== "editing" || !input || !live || input.queue.some((q) => q.id === edit.entry)) return edit;
  return { ...edit, phase: "gone" };
}

/** The edit after a save that changed nothing: its text always stays. */
export function editRefused(edit: QueueEdit, err: unknown, input: SessionInputView | null): QueueEdit {
  if (isGone(err)) return { ...edit, phase: "gone", failure: null };
  const failed: QueueEdit = { ...edit, phase: "editing", failure: errorKeyOf(err) };
  const listed = input?.queue.find((q) => q.id === edit.entry);
  if (!isRefusal(err, "queue_pictures_changed") || !listed) return failed;
  const pictures = names(listed);
  return { ...failed, pictures, kept: pictures.map(() => true) };
}

/** A message being taken back, held until it is known where the message is. */
export interface QueueTake {
  entry: number;
  text: string;
  pictures: string[];
  /** How many listed messages read the same at the press, this one included. */
  equal: number;
  /** No answer came: why, and the newest open then. Only the input of a later open tells where the message is. */
  lost: { reason: MessageId; opened: number } | null;
}

const reads = (entry: QueuedView, text: string, pictures: readonly string[]): boolean =>
  entry.text === text && entry.pictures.length === pictures.length && entry.pictures.every((p, i) => p.name === pictures[i]);

export function startTake(entry: QueuedView, queue: readonly QueuedView[]): QueueTake {
  const pictures = names(entry);
  return { entry: entry.id, text: entry.text, pictures, equal: queue.filter((q) => reads(q, entry.text, pictures)).length, lost: null };
}

/** The take after its request failed: null when the service refused it and said why, so that the message still
 * waits. Any other failure leaves it open where the message is. */
export function takeLost(take: QueueTake, err: unknown, opened: number): QueueTake | null {
  if (err instanceof ApiError && err.code === "refused" && err.reason) return null;
  return { ...take, lost: { reason: errorKeyOf(err), opened } };
}

/** By its id, or by as many messages that read the same: a daemon that started again gives them new ids. */
export function stillQueued(take: QueueTake, queue: readonly QueuedView[]): boolean {
  return queue.some((q) => q.id === take.entry) || queue.filter((q) => reads(q, take.text, take.pictures)).length >= take.equal;
}

/** Whether a live transcript has to be opened again to tell where the message is. */
export const needsReopen = (take: QueueTake | null, live: boolean, opened: number): boolean => live && take?.lost != null && opened <= take.lost.opened;

/** Where a message whose take-back got no answer is: still in the queue, sent now and on its way to the agent (#3218),
 * out of both, or not known yet. */
export function settled(take: QueueTake, input: SessionInputView | null, live: boolean, opened: number): "wait" | "queued" | "handed" | "taken" {
  if (!take.lost || !input || !live || opened <= take.lost.opened) return "wait";
  // By its id alone: a daemon that started again hands nothing over, and another message may read the same.
  if (input.handed?.some((h) => h.id === take.entry)) return "handed";
  return stillQueued(take, input.queue) ? "queued" : "taken";
}

/** `text` put after what the prompt already holds. */
export const appended = (draft: string, text: string): string => (draft === "" ? text : text === "" ? draft : `${draft}\n\n${text}`);
