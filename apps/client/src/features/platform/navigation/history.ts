// Back/Forward over the home screen's views (#2061 T087, FR-040; 2174 FR-005, FR-030): opening a
// session pushes a browser history entry `?session=<id>`, a worktree's Changes `?changes=<location>`, its Runs `?runs=<location>` (#1956),
// a file picked in a narrow Changes `&file=<path>`, and the phone's modal drawer `&drawer=1` over the
// view it opened on. Entries go through expo-router, so its own history stays in step, and the
// browser's Back/Forward reopen them. A view reached that way is marked `fromHistory`, so the content
// pane leaves keyboard focus with the app (T088).
import { useCallback, useEffect, useReducer, useRef } from "react";
import { useGlobalSearchParams, useRouter } from "expo-router";
import { locationId as toLocationId, sessionId as toSessionId, type LocationId, type SessionId } from "@micold/protocol";

/** What the home screen shows: the list (nothing set), a session, or a worktree's Runs; a worktree's
 * Changes open over the list or a session, which stays behind them (#2381 M5.5). */
export interface HomeView {
  session?: SessionId;
  changes?: LocationId;
  /** A worktree's Runs screen (#1956): its sessions in two groups. */
  runs?: LocationId;
  /** The board task whose changes an open Changes view reviews (#3178). */
  task?: string;
  file?: string;
  drawer?: boolean;
}

export interface SessionHistory {
  open: SessionId | undefined;
  changes: LocationId | undefined;
  runs: LocationId | undefined;
  /** The task the Changes view reviews, when it was opened for one (#3178). */
  task: string | undefined;
  /** The file a narrow Changes view shows as its own level. */
  file: string | undefined;
  /** The phone's modal drawer is open over the view. */
  drawer: boolean;
  /** True when the view was reached by Back/Forward (or the page's URL), not by a click or a key. */
  fromHistory: boolean;
  go(id: SessionId | undefined): void;
  /** Like `go`, but replaces the current entry: for a session that ended, so Back skips it. */
  replace(id: SessionId | undefined): void;
  openChanges(id: LocationId): void;
  /** Another session in place of the one behind an open Changes view, which stays (the current entry is replaced). */
  switchSession(id: SessionId): void;
  /** The session behind the view is gone: its entry is replaced, and an open Changes view stays. */
  leaveSession(): void;
  openRuns(id: LocationId): void;
  /** A narrow Changes view's file level (pushed), or back to its list (`undefined`). */
  openFile(path: string | undefined): void;
  /** The in-app back arrow: one level up (file → Changes → list, session → list), as Back would. */
  up(): void;
  openDrawer(): void;
  closeDrawer(): void;
}

const KEYS = ["session", "changes", "task", "runs", "file", "drawer"] as const;
const keyOf = (v: HomeView) => JSON.stringify([v.session ?? null, v.changes ?? null, v.runs ?? null, v.task ?? null, v.file ?? null, !!v.drawer]);

/** The view one level above `v`. */
function parentOf(v: HomeView): HomeView {
  if (v.drawer) return { ...v, drawer: false };
  const under = v.session ? { session: v.session } : {};
  if (v.file !== undefined && v.changes) return { ...under, changes: v.changes, ...(v.task ? { task: v.task } : {}) };
  return v.changes ? under : {};
}

/**
 * The entries this page went through, in module state so a remount of the home screen keeps it
 * (2174 review F7). `pos` is the entry shown; a `popstate` is told Back from Forward by whether the
 * URL it lands on is the entry below or above (F6). `pending` holds a `router.back()` until the URL
 * changes (or on a `popstate`, or after `PENDING_MS`), so a double tap goes up one level (F5).
 */
const PENDING_MS = 500;
let pendingTimer: ReturnType<typeof setTimeout> | undefined;

export const trail = {
  keys: [] as string[],
  pos: 0,
  pending: false,
  reset(key: string) {
    this.keys = [key];
    this.pos = 0;
    this.pending = false;
  },
  /** The page was left for one that keeps no trail (the coordinator desk): what is below its next entry is
   * not known, so the back arrow replaces that entry instead of going back to the other page (#2989). */
  leave() {
    this.keys = [];
    this.pos = 0;
    this.pending = false;
  },
  push(key: string) {
    this.keys = [...this.keys.slice(0, this.pos + 1), key];
    this.pos = this.keys.length - 1;
  },
  replaceTop(key: string) {
    this.keys = [...this.keys.slice(0, this.pos), key];
  },
  /** The URL now shows `key`; by the browser's history when `popped`. */
  reached(key: string, popped: boolean) {
    this.pending = false;
    if (this.keys[this.pos] === key) return;
    if (!popped) return this.reset(key);
    if (this.pos > 0 && this.keys[this.pos - 1] === key) this.pos -= 1;
    else if (this.keys[this.pos + 1] === key) this.pos += 1;
    else this.reset(key);
  },
};

/** `pathname` is the page the entries belong to: the home screen, or Settings for its modal drawer. */
export function useSessionHistory(pathname = "/"): SessionHistory {
  const router = useRouter();
  const params = useGlobalSearchParams<Record<string, string | string[]>>();
  const one = (k: string) => {
    const v = params[k];
    return Array.isArray(v) ? v[0] : v;
  };
  const rawSession = one("session");
  const rawChanges = one("changes");
  const rawRuns = one("runs");
  const rawTask = one("task");
  const rawFile = one("file");
  const view: HomeView = {
    ...(rawSession ? { session: toSessionId(rawSession) } : {}),
    ...(rawChanges ? { changes: toLocationId(rawChanges) } : rawRuns && !rawSession ? { runs: toLocationId(rawRuns) } : {}),
    ...(rawChanges && rawTask ? { task: rawTask } : {}),
    ...(rawChanges && rawFile ? { file: rawFile } : {}),
    ...(one("drawer") === "1" ? { drawer: true } : {}),
  };
  const key = keyOf(view);
  // The browser's Back/Forward fire `popstate`; a URL change after one is history, any other is ours.
  const popped = useRef(true);
  // The last view asked for and not reached yet: a second request for it adds no entry.
  const asked = useRef<{ key: string } | null>(null);
  useEffect(() => {
    if (typeof window === "undefined" || typeof window.addEventListener !== "function") return;
    const listener = () => {
      popped.current = true;
      asked.current = null;
      trail.pending = false;
    };
    window.addEventListener("popstate", listener);
    return () => window.removeEventListener("popstate", listener);
  }, []);
  const seen = useRef<{ key: string; view: HomeView; fromHistory: boolean } | null>(null);
  if (!seen.current || seen.current.key !== key) {
    trail.reached(key, popped.current);
    seen.current = { key, view, fromHistory: popped.current };
    popped.current = false;
    asked.current = null;
  } else if (asked.current?.key === key) asked.current = null;
  const others = useRef(params);
  others.current = params;
  const [, rerender] = useReducer((n: number) => n + 1, 0);
  const navigate = useCallback(
    (target: HomeView, how: "push" | "replace") => {
      const k = keyOf(target);
      if (asked.current && asked.current.key === k) return;
      if (!asked.current && seen.current?.key === k) {
        // Opened again by hand: it takes the keyboard now.
        if (seen.current?.fromHistory) {
          seen.current = { ...seen.current, fromHistory: false };
          rerender();
        }
        return;
      }
      asked.current = { key: k };
      popped.current = false;
      if (how === "push") trail.push(k);
      else trail.replaceTop(k);
      // The page's other query parameters stay (one value each).
      const next: Record<string, string> = {};
      for (const [name, v] of Object.entries(others.current)) {
        const first = Array.isArray(v) ? v[0] : v;
        if (!(KEYS as readonly string[]).includes(name) && typeof first === "string") next[name] = first;
      }
      if (target.session) next.session = target.session;
      if (target.changes) next.changes = target.changes;
      if (target.task && target.changes) next.task = target.task;
      if (target.runs) next.runs = target.runs;
      if (target.file !== undefined && target.changes) next.file = target.file;
      if (target.drawer) next.drawer = "1";
      router[how]({ pathname, params: next } as never);
    },
    [router, pathname],
  );
  // From an open drawer, a destination replaces the drawer's entry: Back then skips the drawer.
  const open = useCallback((target: HomeView) => navigate(target, seen.current?.view.drawer ? "replace" : "push"), [navigate]);
  const go = useCallback((id: SessionId | undefined) => open(id ? { session: id } : {}), [open]);
  const replace = useCallback((id: SessionId | undefined) => navigate(id ? { session: id } : {}, "replace"), [navigate]);
  /** The session shown, which Changes and its files are opened over. */
  const behind = useCallback((): HomeView => {
    const session = seen.current?.view.session;
    return session ? { session } : {};
  }, []);
  const openChanges = useCallback((id: LocationId) => open({ ...behind(), changes: id }), [open, behind]);
  const openRuns = useCallback((id: LocationId) => open({ runs: id }), [open]);
  /** The Changes view shown, with its file. */
  const over = useCallback((): HomeView => {
    const { changes, task, file } = seen.current?.view ?? {};
    return changes ? { changes, ...(task ? { task } : {}), ...(file !== undefined ? { file } : {}) } : {};
  }, []);
  const switchSession = useCallback((id: SessionId) => navigate({ ...over(), session: id }, "replace"), [navigate, over]);
  const leaveSession = useCallback(() => navigate(over(), "replace"), [navigate, over]);
  const up = useCallback(() => {
    const current = seen.current?.view ?? {};
    if (trail.pending) return;
    const parent = keyOf(parentOf(current));
    if (trail.pos > 0 && trail.keys[trail.pos - 1] === parent) {
      popped.current = true;
      trail.pending = true;
      // A back that never changes the URL must not leave the arrow dead.
      clearTimeout(pendingTimer);
      pendingTimer = setTimeout(() => {
        trail.pending = false;
      }, PENDING_MS);
      router.back();
    } else navigate(parentOf(current), "replace");
  }, [navigate, router]);
  const openFile = useCallback(
    (path: string | undefined) => {
      const { changes, task } = seen.current?.view ?? {};
      if (!changes) return;
      if (path === undefined) {
        if (seen.current?.view.file !== undefined) up();
      } else navigate({ ...behind(), changes, ...(task ? { task } : {}), file: path }, "push");
    },
    [navigate, up, behind],
  );
  const openDrawer = useCallback(() => {
    const current = seen.current?.view ?? {};
    if (!current.drawer) navigate({ ...current, drawer: true }, "push");
  }, [navigate]);
  const closeDrawer = useCallback(() => {
    if (seen.current?.view.drawer) up();
  }, [up]);
  return {
    open: view.session,
    changes: view.changes,
    runs: view.runs,
    task: view.task,
    file: view.file,
    drawer: !!view.drawer,
    fromHistory: seen.current.fromHistory,
    go,
    replace,
    openChanges,
    switchSession,
    leaveSession,
    openRuns,
    openFile,
    up,
    openDrawer,
    closeDrawer,
  };
}
