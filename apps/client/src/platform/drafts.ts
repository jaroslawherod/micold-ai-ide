// What the user has half typed, kept outside the component that shows it (#2989): the router mounts a page
// afresh for each history entry, so opening a drawer, a view or a worker would otherwise drop it. In memory
// only: a reload starts empty, and so does the next person to sign in (`signOut.ts`).
import { useCallback } from "react";
import { create } from "zustand";

const useDrafts = create<Record<string, unknown>>()(() => ({}));

/** State under `key` that outlives its component. `empty` must keep its identity; setting it forgets the draft. */
export function useDraft<T>(key: string, empty: T): [T, (next: T | ((now: T) => T)) => void] {
  const value = useDrafts((s) => (key in s ? (s[key] as T) : empty));
  const set = useCallback(
    (next: T | ((now: T) => T)) =>
      useDrafts.setState((s) => {
        const now = key in s ? (s[key] as T) : empty;
        const value = typeof next === "function" ? (next as (now: T) => T)(now) : next;
        if (value === now) return s;
        const rest = Object.fromEntries(Object.entries(s).filter(([k]) => k !== key));
        return value === empty ? rest : { ...rest, [key]: value };
      }, true),
    [key, empty],
  );
  return [value, set];
}

export const resetDrafts = (): void => useDrafts.setState({}, true);
