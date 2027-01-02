// What the desk's address says, and the ways it changes (#2989, contracts/desk-ui.md). Picking a coordinator
// and opening the phone's drawer are entries of their own, so the browser's Back undoes them; parameters
// that are not the desk's own stay.
import { useCallback, useRef } from "react";
import { useGlobalSearchParams, useRouter } from "expo-router";

type Params = Record<string, string | string[]>;

/** The parameters that say what is open on one coordinator: a pick drops them. */
const OPENED = ["view", "question", "worker", "drawer", "file"] as const;

const without = (params: Params, ...keys: readonly string[]): Params => Object.fromEntries(Object.entries(params).filter(([k]) => !keys.includes(k)));

/** What the desk shows in the chat's place; the full desk only `state` and `settings`, the rest being beside it. */
export const DESK_VIEWS = ["needs", "board", "workers", "queue", "state", "settings", "activity"] as const;
export type DeskViewId = (typeof DESK_VIEWS)[number];

export interface DeskAddress {
  id: string | undefined;
  /** The phone's drawer is open over the desk. */
  drawer: boolean;
  /** Shows coordinator `id`; from the open drawer in place of the drawer's entry. The one shown stays as it is. */
  pick(id: string): void;
  /** Names the coordinator the desk settled on, in place of an address that names none that exists. */
  settle(id: string): void;
  /** The worker whose session is in the centre, by its unit. */
  worker: string | undefined;
  /** `coordinator` names the worker's own one where that is not the one shown: the desk goes to it. */
  openWorker(unit: string, coordinator?: string): void;
  /** Back to where the worker was opened from. */
  closeWorker(): void;
  view: DeskViewId | undefined;
  /** The question to bring into view in the view `needs`. In the address, since the desk is mounted afresh for it. */
  question: string | undefined;
  /** Shows a view, at `question` if named; in place of an open one, so that one Back is the chat. */
  openView(view: DeskViewId, question?: string): void;
  closeView(): void;
  /** Shows the open worker's steps and recent actions over its session, where there is no column (#3524). */
  openActivity(): void;
  /** The file of the state area that is open in the view `state` (#3160). */
  file: string | undefined;
  openFile(path: string): void;
  closeFile(): void;
  /** Leaves the view alone: a worker over it stays. */
  dropView(): void;
  /** Leaves the view and the worker, as a tab does. */
  closeAll(): void;
  openDrawer(): void;
  closeDrawer(): void;
}

export function useDeskAddress(): DeskAddress {
  const router = useRouter();
  const params = useGlobalSearchParams<Params>();
  const now = useRef(params);
  now.current = params;
  const one = (k: string) => {
    const v = params[k];
    return (Array.isArray(v) ? v[0] : v) || undefined;
  };
  const go = useCallback((how: "push" | "replace", next: Params) => router[how]({ pathname: "/coordinator", params: next } as never), [router]);
  const at = useCallback((id: string) => ({ ...without(now.current, ...OPENED), id }), []);
  const leave = useCallback((key: string) => (router.canGoBack() ? router.back() : go("replace", without(now.current, key, ...(key === "view" ? ["question", "file"] : [])))), [router, go]);
  const view = one("view");
  return {
    id: one("id"),
    view: DESK_VIEWS.find((v) => v === view),
    question: one("question"),
    openView: useCallback(
      (next, question) => go(now.current.view || now.current.worker ? "replace" : "push", { ...without(now.current, "worker", "question", "file"), view: next, ...(question ? { question } : {}) }),
      [go],
    ),
    closeView: useCallback(() => leave("view"), [leave]),
    openActivity: useCallback(() => go("push", { ...now.current, view: "activity" }), [go]),
    file: one("file"),
    openFile: useCallback((path) => go(now.current.file ? "replace" : "push", { ...now.current, file: path }), [go]),
    closeFile: useCallback(() => leave("file"), [leave]),
    dropView: useCallback(() => {
      if (now.current.worker) go("replace", without(now.current, "view", "question"));
      else leave("view");
    }, [go, leave]),
    closeAll: useCallback(() => {
      const { view: v, worker: w } = now.current;
      if (v && w) go("replace", without(now.current, "view", "question", "worker"));
      else if (v || w) leave(v ? "view" : "worker");
    }, [go, leave]),
    worker: one("worker"),
    openWorker: useCallback(
      (unit, coordinator) => {
        const other = coordinator !== undefined && coordinator !== now.current.id;
        go(now.current.worker ? "replace" : "push", { ...(other ? at(coordinator) : now.current), worker: unit });
      },
      [go, at],
    ),
    closeWorker: useCallback(() => leave("worker"), [leave]),
    drawer: one("drawer") === "1",
    pick: useCallback(
      (id) => {
        const { id: shown, view: v, worker: w, drawer } = now.current;
        if (shown !== id || v || w) go(drawer ? "replace" : "push", at(id));
        else if (drawer) leave("drawer");
      },
      [go, at, leave],
    ),
    settle: useCallback((id) => go("replace", at(id)), [go, at]),
    openDrawer: useCallback(() => go("push", { ...now.current, drawer: "1" }), [go]),
    closeDrawer: useCallback(() => leave("drawer"), [leave]),
  };
}
