// A stand-in for expo-router's search params and router (#2061 T087): `push`/`replace` set the
// `session` param, `back`/`forward` walk the entries like the browser does. Use with
// `jest.mock("expo-router", () => require("../support/mockRouter").expoRouter)`.
import { useSyncExternalStore } from "react";

type Params = Record<string, string>;
let entries: Params[] = [{}];
let at = 0;
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

function to(href: { params?: Params }, how: "push" | "replace") {
  const params = { ...(href.params ?? {}) };
  if (how === "push") {
    entries = [...entries.slice(0, at + 1), params];
    at += 1;
  } else entries[at] = params;
  emit();
}

export const routerCalls: { push: jest.Mock; replace: jest.Mock; back: jest.Mock } = {
  push: jest.fn((href) => to(href, "push")),
  replace: jest.fn((href) => to(href, "replace")),
  back: jest.fn(() => back()),
};

/** Resets to one entry with `params`, as a page loaded with that URL. */
export function loadPage(params: Params = {}) {
  entries = [params];
  at = 0;
  routerCalls.push.mockClear();
  routerCalls.replace.mockClear();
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
  useRouter: () => routerCalls,
};
