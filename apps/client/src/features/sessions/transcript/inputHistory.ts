// The rules of the composer's input history (2376, data-model.md): which texts Up and Down step through,
// and the steps. Pure: the history is derived from the transcript and nothing is stored (FR-002, D1).
import type { ContentEntry } from "@micold/protocol";

/** The transcript cuts a longer text (`MAX_ENTRY_TEXT` in micold-core), in bytes of UTF-8. */
const MAX_ENTRY_BYTES = 64 * 1024;

/** How a text in the user's name starts when the agent or its CLI wrote it (spec.md *Terms*). */
const NOBODY_SENT = [
  "[Request interrupted by user",
  "<local-command-",
  "<bash-",
  "<task-notification>",
  "<system-reminder>",
  "<command-name>",
  "<command-message>",
  "This session is being continued from a previous conversation",
];

const canBeRecalled = (text: string) => text.trim() !== "" && !NOBODY_SENT.some((start) => text.startsWith(start));

/** Whether `e` is a message sent to this session that the transcript holds whole. */
const isSent = (e: ContentEntry) => e.role === "user" && e.kind === "text" && !e.truncated && !e.parent_tool_use_id && canBeRecalled(e.text);

/** A text sent from this composer that the transcript does not show yet (FR-003). */
export interface OwnSend {
  /** Names it to `removeOwnSend`, as its `after` can change while the answer is awaited. */
  readonly id: number;
  readonly text: string;
  /** The newest entry held when it was sent: only a later one can be its own. */
  readonly after: ContentEntry | undefined;
  /** The entry of a message sent later: this one is older, so no longer the newest (US1-3). */
  readonly before?: ContentEntry;
}

/** `own` with `send`, unless the history would leave its text out. */
export function addOwnSend(own: readonly OwnSend[], send: OwnSend): readonly OwnSend[] {
  if (!canBeRecalled(send.text) || new TextEncoder().encode(send.text).length > MAX_ENTRY_BYTES) return own;
  return [...own, send];
}

/** `own` without the one whose prompt was refused. */
export const removeOwnSend = (own: readonly OwnSend[], id: number): readonly OwnSend[] => own.filter((o) => o.id !== id);

/** `own` without the sends that `entries` now shows. One entry settles one send, the oldest first; the
 * later equal ones then wait for an entry after it. An `after` that is no longer held (the transcript was
 * reopened, and numbers from 1 again) rules nothing out. A send older than the settled one is placed before
 * its entry, as its own may never come; it is dropped when that entry is no longer held, or when a later
 * send has its text: the next equal entry is then that one's. */
export function settleOwnSends(own: readonly OwnSend[], entries: readonly ContentEntry[]): readonly OwnSend[] {
  let left: OwnSend[] = [];
  const settledBy = new Map<string, ContentEntry>();
  for (const [i, send] of own.entries()) {
    if (send.before && own.slice(i + 1).some((later) => later.text === send.text)) continue;
    const after = settledBy.get(send.text) ?? send.after;
    const from = after && entries.includes(after) ? after.seq : 0;
    const shown = entries.find((e) => e.seq > from && e.text === send.text && isSent(e));
    if (shown) {
      settledBy.set(send.text, shown);
      left = left.map((older) => (older.before ? older : { ...older, before: shown }));
    } else if (!send.before || entries.includes(send.before)) left.push({ ...send, after });
  }
  return left.length === own.length ? own : left;
}

/** The history, oldest first; equal neighbours count once (FR-002). Line breaks are one character each, as
 * a text field makes them: the caret's offsets count them so. */
export function historyOf(entries: readonly ContentEntry[], own: readonly OwnSend[]): string[] {
  const placed = own.filter((o) => o.before);
  const inOrder = entries.filter(isSent).flatMap((e) => [...placed.filter((o) => o.before === e), e]);
  const texts = [...inOrder, ...own.filter((o) => !o.before)].map((sent) => sent.text.replace(/\r\n?/g, "\n"));
  return texts.filter((text, i) => text !== texts[i - 1]);
}

/** Where the user is in the history; there is none (`null`) while the draft is shown. */
export interface Browsing {
  /** The history as it was at the first Up, so arriving messages do not shift the steps (FR-012). */
  readonly texts: readonly string[];
  /** Which of `texts` is shown. */
  readonly at: number;
  /** The changed texts, by index (FR-008). */
  readonly edits: Readonly<Record<number, string>>;
  /** What the field held at the first Up (FR-007). */
  readonly draft: string;
  /** Neither the text nor the caret changed since the step: the arrows go on stepping (FR-006). */
  readonly untouched: boolean;
}

export const shownText = (b: Browsing): string => b.edits[b.at] ?? b.texts[b.at] ?? "";

/** One message older; the first step starts from the draft `field` over `history`. The same state on the
 * oldest message, `null` when there is no history. */
export function stepUp(b: Browsing | null, field: string, history: readonly string[]): Browsing | null {
  if (!b) return history.length === 0 ? null : { texts: history, at: history.length - 1, edits: {}, draft: field, untouched: true };
  return b.at === 0 ? b : { ...b, at: b.at - 1, untouched: true };
}

/** One message newer; `null` when that is the draft. */
export const stepDown = (b: Browsing): Browsing | null => (b.at === b.texts.length - 1 ? null : { ...b, at: b.at + 1, untouched: true });

/** The shown message was changed to `text`. */
export const editShown = (b: Browsing, text: string): Browsing => ({ ...b, edits: { ...b.edits, [b.at]: text }, untouched: false });

/** The caret was moved, or text selected, in the shown message. */
export const touchShown = (b: Browsing): Browsing => (b.untouched ? { ...b, untouched: false } : b);
