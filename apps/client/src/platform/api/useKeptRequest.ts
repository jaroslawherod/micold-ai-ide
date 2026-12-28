// A card's one request at a time (3069): as `useRequest`, but kept outside the card under `key`, since a
// hidden column or another view unmounts the card while the request runs. What it came to is written from the
// request itself, so it is there when the card is back, and no second request starts over a running one.
import { useCallback } from "react";
import type { MessageId } from "../../i18n/catalog";
import { useDraft } from "../drafts";
import { errorKeyOf } from "./errors";

interface Kept {
  /** The request under way. */
  pending?: symbol;
  failure: MessageId | null;
}

const IDLE: Kept = { failure: null };

export function useKeptRequest(key: string) {
  const [kept, setKept] = useDraft<Kept>(`request:${key}`, IDLE);
  const run = useCallback(
    <T>(request: () => Promise<T>, onDone: (value: T) => void) => {
      const pending = Symbol();
      let taken = false;
      setKept((now) => {
        if (now.pending) return now;
        taken = true;
        return { pending, failure: null };
      });
      if (!taken) return;
      // Nothing is written for a request that signing out has forgotten since.
      const end = (next: Kept, then?: () => void) => {
        let ours = false;
        setKept((now) => {
          ours = now.pending === pending;
          return ours ? next : now;
        });
        // Outside the write above: it writes drafts too.
        if (ours) then?.();
      };
      request().then(
        (value) => end(IDLE, () => onDone(value)),
        (err: unknown) => end({ failure: errorKeyOf(err) }),
      );
    },
    [setKept],
  );
  const clear = useCallback(() => setKept((now) => (now.failure ? IDLE : now)), [setKept]);
  return { busy: kept.pending !== undefined, failure: kept.failure, run, clear };
}
