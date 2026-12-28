// Sidebar state that outlives the home page (2198 M1, data-model.md): the router mounts the page and the
// sidebar afresh for each `?session=` entry, so what the user opened, closed and picked, and which
// session ids the feed has listed, live in module stores. All reset on sign-out (`signOut.ts`).
import type { SessionFilter } from "../overview/triage";
import { create } from "zustand";
import type { LocationId, RowKey, SessionId } from "@micold/protocol";

interface SidebarState {
  /** The open session whose worktrees were last opened for it: revealed once per open id (M4b). */
  revealedSession: SessionId | undefined;
  /** The user's own openings and closings, over the default (daemons, projects, `default` rows). */
  opened: ReadonlySet<RowKey>;
  closed: ReadonlySet<RowKey>;
  /** Opens or closes one row by hand. */
  setOpen(key: RowKey, on: boolean): void;
  /** `session` is now open: its ancestors `keys` open (`undefined`: no session open, forget the reveal). */
  reveal(session: SessionId | undefined, keys?: readonly RowKey[]): void;
  reset(): void;
}

const without = (set: ReadonlySet<RowKey>, key: RowKey) => {
  if (!set.has(key)) return set;
  const next = new Set(set);
  next.delete(key);
  return next;
};
const withKey = (set: ReadonlySet<RowKey>, key: RowKey) => (set.has(key) ? set : new Set(set).add(key));

const empty = { revealedSession: undefined, opened: new Set<RowKey>(), closed: new Set<RowKey>() };

export const useSidebarState = create<SidebarState>()((set) => ({
  ...empty,
  setOpen: (key, on) => set((s) => ({ opened: on ? withKey(s.opened, key) : without(s.opened, key), closed: on ? without(s.closed, key) : withKey(s.closed, key) })),
  reveal: (session, keys = []) =>
    set((s) => ({
      revealedSession: session,
      opened: keys.reduce(withKey, s.opened),
      closed: keys.reduce(without, s.closed),
    })),
  reset: () => set({ ...empty, opened: new Set(), closed: new Set() }),
}));

interface PickedWorktree {
  /** The worktree picked in the tree, also in the phone's modal drawer: where New session opens (FR-003). */
  location: LocationId | undefined;
  pick(location: LocationId | undefined): void;
}

export const usePickedWorktree = create<PickedWorktree>()((set) => ({
  location: undefined,
  pick: (location) => set({ location }),
}));

/** All sessions' chosen filter (3069 FR-004): per window, kept while a session is open. */
export const useSessionFilter = create<{ filter: SessionFilter; pick(filter: SessionFilter): void }>()((set) => ({
  filter: "all",
  pick: (filter) => set({ filter }),
}));

/** The session ids a snapshot has listed, so a remount does not forget them (FR-004). */
export const seenSessions = new Set<SessionId>();

/** Forgets everything above: the next person to sign in starts from nothing. */
export function resetSidebarState(): void {
  useSidebarState.getState().reset();
  usePickedWorktree.getState().pick(undefined);
  useSessionFilter.getState().pick("all");
  seenSessions.clear();
}
