/** @jest-environment jsdom */
// Back/Forward over opened sessions (#2061 T087, T088): history entries `?session=<id>`, through
// expo-router (mocked here as browser-like entries).
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { sessionId } from "@micold/protocol";
import { back, entryCount, forward, loadPage, routerCalls } from "../support/mockRouter";
import { useSessionHistory } from "../../src/features/navigation/history";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);

const a = sessionId("a");
const b = sessionId("b");

const roots: ReturnType<typeof createRoot>[] = [];
afterEach(() => act(() => roots.splice(0).forEach((r) => r.unmount())));

/** Renders the hook in react-dom; `result.current` is its latest value. */
function renderHook() {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  const result = {} as { current: ReturnType<typeof useSessionHistory> };
  function Probe() {
    result.current = useSessionHistory();
    return null;
  }
  const root = createRoot(document.createElement("div"));
  roots.push(root);
  act(() => root.render(createElement(Probe)));
  return { result };
}

describe("useSessionHistory", () => {
  beforeEach(() => loadPage());

  it("opens the session the page's URL names, without taking focus", () => {
    loadPage({ session: "a" });
    const { result } = renderHook();
    expect(result.current).toMatchObject({ open: a, fromHistory: true });
  });

  it("pushes an entry per opened session, and Back/Forward reopen them from history", () => {
    const { result } = renderHook();
    act(() => result.current.go(a));
    act(() => result.current.go(b));
    expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/", params: { session: "b" } });
    expect(entryCount()).toBe(3);
    expect(result.current).toMatchObject({ open: b, fromHistory: false });
    act(() => result.current.go(b));
    expect(entryCount()).toBe(3);

    act(() => back());
    expect(result.current).toMatchObject({ open: a, fromHistory: true });
    act(() => forward());
    expect(result.current).toMatchObject({ open: b, fromHistory: true });
    act(() => back());
    act(() => back());
    expect(result.current).toMatchObject({ open: undefined, fromHistory: true });
  });

  it("opening the same session again by hand gives focus back to it", () => {
    loadPage({ session: "a" });
    const { result } = renderHook();
    act(() => result.current.go(a));
    expect(result.current).toMatchObject({ open: a, fromHistory: false });
    expect(routerCalls.push).not.toHaveBeenCalled();
  });

  it("replaces the entry for an ended session, so Back skips it", () => {
    const { result } = renderHook();
    act(() => result.current.go(a));
    act(() => result.current.replace(undefined));
    expect(entryCount()).toBe(2);
    expect(result.current).toMatchObject({ open: undefined, fromHistory: false });
    act(() => back());
    expect(result.current.open).toBeUndefined();
  });

  it("pushes once for a double request, and marks fast requests by hand, keeping other parameters", () => {
    loadPage({ x: "1" });
    const { result } = renderHook();
    act(() => {
      result.current.go(a);
      result.current.go(a);
    });
    expect(routerCalls.push).toHaveBeenCalledTimes(1);
    expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/", params: { x: "1", session: "a" } });
    act(() => {
      result.current.go(b);
      result.current.go(a);
    });
    expect(entryCount()).toBe(4);
    expect(result.current).toMatchObject({ open: a, fromHistory: false });
    act(() => back());
    expect(result.current).toMatchObject({ open: b, fromHistory: true });
  });
});
