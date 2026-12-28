// A stand-in for expo-router's search params and router (#2061 T087): `push`/`replace` set the
// `session` param, `back`/`forward` walk the entries like the browser does. Use with
// `jest.mock("expo-router", () => require("../support/mockRouter").expoRouter)`.
import { useSyncExternalStore } from "react";

type Params = Record<string, string>;
let entries: Params[] = [{}];
let paths: string[] = ["/"];
let at = 0;
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

function to(href: string | { pathname?: string; params?: Params }, how: "push" | "replace") {
  const params = typeof href === "string" ? {} : { ...(href.params ?? {}) };
  const path = typeof href === "string" ? href : ((href as { pathname?: string }).pathname ?? "/");
  if (how === "push") {
    entries = [...entries.slice(0, at + 1), params];
    paths = [...paths.slice(0, at + 1), path];
    at += 1;
  } else {
    entries[at] = params;
    paths[at] = path;
  }
  emit();
}

export const routerCalls: { push: jest.Mock; replace: jest.Mock; setParams: jest.Mock; back: jest.Mock; canGoBack: jest.Mock } = {
  push: jest.fn((href) => to(href, "push")),
  replace: jest.fn((href) => to(href, "replace")),
  setParams: jest.fn((params: Params) => {
    entries[at] = { ...entries[at], ...params };
    emit();
  }),
  back: jest.fn(() => back()),
  canGoBack: jest.fn(() => at > 0),
};

/** Resets to one entry with `params`, as a page loaded with that URL. */
export function loadPage(params: Params = {}, path = "/") {
  entries = [params];
  paths = [path];
  at = 0;
  routerCalls.push.mockClear();
  routerCalls.replace.mockClear();
  routerCalls.setParams.mockClear();
  routerCalls.back.mockClear();
  emit();
}

const popstate = () => {
  if (typeof window !== "undefined" && typeof PopStateEvent === "function") window.dispatchEvent(new PopStateEvent("popstate"));
};

/** The browser's Back: `popstate`, then the router's params change. */
export function back() {
  at = Math.max(0, at - 1);
  popstate();
  emit();
}

export function forward() {
  at = Math.min(entries.length - 1, at + 1);
  popstate();
  emit();
}

export const entryCount = () => entries.length;

export const expoRouter = {
  useGlobalSearchParams: () => useSyncExternalStore(subscribe, () => entries[at]!),
  useLocalSearchParams: () => useSyncExternalStore(subscribe, () => entries[at]!),
  usePathname: () => useSyncExternalStore(subscribe, () => paths[at]!),
  useRouter: () => routerCalls,
};
