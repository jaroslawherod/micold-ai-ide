// One read of a section of the page (#3109, FR-006, FR-007): asked for when its place is first shown, its value
// kept on screen while it is asked again, and asked again on a return only when the last answer was a failure.
import { useEffect, useMemo, useRef } from "react";
import { useStore } from "zustand";
import { createStore } from "zustand/vanilla";
import type { MessageId } from "../../i18n/catalog";
import { useShown } from "../shown";
import { errorKeyOf } from "./errors";

export interface Read<T> {
  /** The last answer; undefined before the first, so what is read is never undefined itself. */
  value: T | undefined;
  /** Why the last read failed; it stays while it is asked again, and an answer ends it. */
  failure: MessageId | null;
  loading: boolean;
  /** Asks, unless a read is under way or its value is there and the last read did not fail. */
  ensure(): void;
  /** Asks again; only the latest read lands. */
  reload(): void;
  /** Puts a save's answer in place, and drops a read under way, which is older. */
  set(value: T): void;
}

const createRead = <T>(read: () => Promise<T>) =>
  createStore<Read<T>>()((put, get) => {
    let round = 0;
    const reload = () => {
      const mine = ++round;
      put({ loading: true });
      read().then(
        (value) => mine === round && put({ value, failure: null, loading: false }),
        (err: unknown) => mine === round && put({ failure: errorKeyOf(err), loading: false }),
      );
    };
    return {
      value: undefined,
      failure: null,
      loading: false,
      ensure() {
        const { value, failure, loading } = get();
        if (!loading && (value === undefined || failure)) reload();
      },
      reload,
      set(value) {
        round += 1;
        put({ value, failure: null, loading: false });
      },
    };
  });

/** A read that nothing asks for until `ensure()`; a new `read` starts over, so give it a stable one. */
export function useLazyRead<T>(read: () => Promise<T>): Read<T> {
  return useStore(useMemo(() => createRead(read), [read]));
}

/** Ensures `read` when the place it is called from is shown, first and on each return. */
export function useEnsured({ ensure }: Pick<Read<unknown>, "ensure">): void {
  const shown = useShown();
  useEffect(() => {
    if (shown) ensure();
  }, [shown, ensure]);
}

/** A read of the place it is called from: asked for when that is shown. */
export function useRead<T>(read: () => Promise<T>): Read<T> {
  const state = useLazyRead(read);
  useEnsured(state);
  return state;
}

/** Asks again when `of`, what the answer was made from, is not the value it was: not at the first render. */
export function useReloadOn(reload: () => void, of: unknown): void {
  const last = useRef(of);
  useEffect(() => {
    if (last.current === of) return;
    last.current = of;
    reload();
  }, [of, reload]);
}
