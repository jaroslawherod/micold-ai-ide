// The composer's input history (2376): Up and Down step through the messages sent to the session. Ties
// the rules (inputHistory.ts) to the keys, the caret and the prompts sent from here. Nothing here is
// rendered: the composer holds the text shown, so the state lives in refs.
import { useLayoutEffect, useRef } from "react";
import type { ContentEntry } from "@micold/protocol";
import { onFirstLine, onLastLine, type FieldCaret } from "../../../platform/caretLines";
import { addOwnSend, editShown, historyOf, removeOwnSend, settleOwnSends, shownText, stepDown, stepUp, touchShown, type Browsing, type OwnSend } from "./inputHistory";

/** What a key press does: left to the browser, or taken, with the text to show if it changes. */
export type HistoryStep = { taken: false } | { taken: true; show?: string };

export interface InputHistory {
  /** Up or Down with no modifier, over the draft or message `text`. */
  step(key: "ArrowUp" | "ArrowDown", text: string, caret: FieldCaret): HistoryStep;
  /** The user changed the text, by typing or through the large editor or the command list. */
  edited(text: string): void;
  /** The field reports its selection; `length` is that of the text it holds. */
  selected(selection: { start: number; end: number }, length?: number): void;
  /** A prompt is being sent; exactly one of the two follows with the answer. */
  sending(text: string): { accepted(): void; refused(): void };
}

const LEFT: HistoryStep = { taken: false };

export function useInputHistory(entries: readonly ContentEntry[]): InputHistory {
  const browsing = useRef<Browsing | null>(null);
  const own = useRef<readonly OwnSend[]>([]);
  const nextId = useRef(0);
  // As they arrive, not at a key press: an entry can leave the transcript again before the next one.
  useLayoutEffect(() => {
    own.current = settleOwnSends(own.current, entries);
  }, [entries]);

  const selected: InputHistory["selected"] = ({ start, end }, length) => {
    const b = browsing.current;
    if (b && (start !== end || end !== (length ?? shownText(b).length))) browsing.current = touchShown(b);
  };

  return {
    step(key, text, caret) {
      // The report of a moved caret can be later than this key.
      selected(caret, caret.text.length);
      const b = browsing.current;
      const isUp = key === "ArrowUp";
      if (!isUp && !b) return LEFT;
      if (!b?.untouched && (caret.start !== caret.end || !(isUp ? onFirstLine(caret) : onLastLine(caret)))) return LEFT;
      if (!isUp && b) {
        browsing.current = stepDown(b);
        return { taken: true, show: browsing.current ? shownText(browsing.current) : b.draft };
      }
      const next = stepUp(b, text, b ? b.texts : historyOf(entries, own.current));
      if (!next) return LEFT;
      if (next === b) return { taken: true };
      browsing.current = next;
      return { taken: true, show: shownText(next) };
    },
    edited(text) {
      if (browsing.current) browsing.current = editShown(browsing.current, text);
    },
    selected,
    sending(text) {
      const id = nextId.current++;
      own.current = addOwnSend(own.current, { id, text, after: entries.at(-1) });
      return {
        accepted: () => {
          browsing.current = null;
        },
        refused: () => {
          own.current = removeOwnSend(own.current, id);
        },
      };
    },
  };
}
