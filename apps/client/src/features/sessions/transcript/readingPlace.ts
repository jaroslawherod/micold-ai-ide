// Where a reader was in a session's transcript (#3046). Opening and closing Changes mounts the screen
// anew (history.ts), so the place is kept here: the first entry in view and where it stood, not a
// scroll offset, since the panel narrows the transcript and its text wraps anew. A reader at the
// bottom keeps none: the new transcript follows its newest entry as it did.
import type { SessionId } from "@micold/protocol";

export interface ReadingPlace {
  /** The entry's `seq`, and how far its top was from the view's, in px (negative above it). */
  seq: number;
  offset: number;
  /** The window of entries shown, so that the entry is in it again (#2249). */
  from: number | null;
  pages: number;
  raw: boolean;
  /** The newest output then, and the unread count, for the jump control. */
  latest: string;
  unreadCount: number;
}

const places = new Map<SessionId, ReadingPlace>();

export const readingPlace = (session: SessionId): ReadingPlace | undefined => places.get(session);

export function keepReadingPlace(session: SessionId, place: ReadingPlace | undefined): void {
  if (place) places.set(session, place);
  else places.delete(session);
}

/** Another session, or none, is shown: a session opened again starts at its newest entry. */
export function forgetReadingPlaces(shown: SessionId | undefined): void {
  for (const session of places.keys()) if (session !== shown) places.delete(session);
}

/** Marks the DOM of the entry `seq` without a box of its own, so the layout is as it was. */
export const entryMark = (seq: number): object => ({ dataSet: { seq: String(seq) }, style: { display: "contents" } });

const boxOf = (mark: Element) => mark.firstElementChild?.getBoundingClientRect();

/** The first entry in the view of `scroller`, if any. */
export function entryInView(scroller: HTMLElement): { seq: number; offset: number } | undefined {
  const top = scroller.getBoundingClientRect().top;
  for (const mark of Array.from(scroller.querySelectorAll("[data-seq]"))) {
    const box = boxOf(mark);
    if (box && box.bottom > top) return { seq: Number(mark.getAttribute("data-seq")), offset: box.top - top };
  }
  return undefined;
}

const EVERY_MS = 50;
/** So many ticks in place end it: what mounts late near the view (ui/Deferred.tsx) has settled. */
const SETTLED = 10;
const AT_MOST = 100;
const READER = ["wheel", "touchstart", "pointerdown", "keydown"];

/**
 * Scrolls `scroller` until the entry of `place` stands where it stood, while the entries load and
 * settle. The reader's own input ends it, as does `wanted` turning false (a send, the jump control).
 * `done` is told whether the entry was found; the returned call gives up without it.
 */
export function holdReadingPlace(scroller: HTMLElement, place: ReadingPlace, wanted: () => boolean, done: (found: boolean) => void): () => void {
  let ticks = 0;
  let still = 0;
  let found = false;
  const stop = () => {
    clearInterval(timer);
    for (const name of READER) scroller.removeEventListener(name, end);
  };
  const end = () => {
    stop();
    done(found);
  };
  const timer = setInterval(() => {
    if (!wanted()) return end();
    const box = scroller.querySelector(`[data-seq="${place.seq}"]`);
    const at = box ? boxOf(box) : undefined;
    if (at) {
      found = true;
      const off = at.top - scroller.getBoundingClientRect().top - place.offset;
      if (Math.abs(off) < 1) still++;
      else {
        still = 0;
        scroller.scrollTop += off;
      }
    }
    if (++ticks >= AT_MOST || still >= SETTLED) end();
  }, EVERY_MS);
  for (const name of READER) scroller.addEventListener(name, end, { passive: true });
  return stop;
}
