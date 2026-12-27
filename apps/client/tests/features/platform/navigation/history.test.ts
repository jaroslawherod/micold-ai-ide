/** @jest-environment jsdom */
// Back/Forward over opened sessions (#2061 T087, T088): history entries `?session=<id>`, through
// expo-router (mocked here as browser-like entries).
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { locationId, sessionId } from "@micold/protocol";
import { back, entryCount, forward, loadPage, routerCalls } from "../../../support/mockRouter";
import { useSessionHistory } from "../../../../src/features/platform/navigation/history";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);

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

  // 2174 T080 (US2, FR-005, FR-030): a worktree's Changes and its picked file have addresses too.
  const loc = locationId("loc-1");

  it("reads ?changes= and &file= from the page's URL", () => {
    loadPage({ changes: "loc-1", file: "src/a.ts" });
    const { result } = renderHook();
    expect(result.current).toMatchObject({ open: undefined, changes: loc, file: "src/a.ts", drawer: false });
  });

  it("writes ?changes= and &file=, and the in-app back from either returns to the list entry", () => {
    const { result } = renderHook();
    act(() => result.current.openChanges(loc));
    expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/", params: { changes: "loc-1" } });
    act(() => result.current.openFile("src/a.ts"));
    expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/", params: { changes: "loc-1", file: "src/a.ts" } });
    expect(entryCount()).toBe(3);
    act(() => result.current.up());
    expect(result.current).toMatchObject({ changes: loc, file: undefined });
    act(() => result.current.up());
    expect(result.current).toMatchObject({ open: undefined, changes: undefined, file: undefined });
  });

  it("the browser's Back from Changes returns to the list", () => {
    const { result } = renderHook();
    act(() => result.current.openChanges(loc));
    act(() => back());
    expect(result.current).toMatchObject({ changes: undefined, fromHistory: true });
  });

  it("opening a session leaves Changes, and Changes opens over the session (#2381 M5.5)", () => {
    const { result } = renderHook();
    act(() => result.current.openChanges(loc));
    act(() => result.current.go(a));
    expect(result.current).toMatchObject({ open: a, changes: undefined });
    act(() => result.current.openChanges(loc));
    expect(result.current).toMatchObject({ open: a, changes: loc });
    act(() => result.current.openFile("src/a.ts"));
    expect(result.current).toMatchObject({ open: a, changes: loc, file: "src/a.ts" });
    act(() => result.current.up());
    act(() => result.current.up());
    expect(result.current).toMatchObject({ open: a, changes: undefined, file: undefined });
  });

  it("an in-app back on a page loaded with that URL replaces its entry with the level above", () => {
    loadPage({ session: "a" });
    const { result } = renderHook();
    act(() => result.current.up());
    expect(entryCount()).toBe(1);
    expect(result.current.open).toBeUndefined();
  });

  it("the modal drawer pushes one entry over the view, and Back pops it", () => {
    loadPage({ session: "a" });
    const { result } = renderHook();
    act(() => result.current.openDrawer());
    expect(result.current).toMatchObject({ open: a, drawer: true });
    expect(entryCount()).toBe(2);
    act(() => back());
    expect(result.current).toMatchObject({ open: a, drawer: false });
  });

  it("closing the drawer pops its entry; a destination chosen in it replaces that entry", () => {
    const { result } = renderHook();
    act(() => result.current.openDrawer());
    act(() => result.current.closeDrawer());
    expect(result.current.drawer).toBe(false);
    expect(entryCount()).toBe(2);
    act(() => result.current.openDrawer());
    act(() => result.current.go(a));
    expect(result.current).toMatchObject({ open: a, drawer: false });
    act(() => back());
    expect(result.current).toMatchObject({ open: undefined, drawer: false });
  });

  // 2174 M3b review A, round 1.
  it("F1: the in-app back from a session over another session opens the list, not the session below", () => {
    const { result } = renderHook();
    act(() => result.current.go(a));
    act(() => result.current.go(b));
    act(() => result.current.up());
    expect(result.current).toMatchObject({ open: undefined, changes: undefined });
    expect(routerCalls.back).not.toHaveBeenCalled();
  });

  it("F5: a double tap on the in-app back while the browser is going back goes up one level", () => {
    const { result } = renderHook();
    act(() => result.current.openChanges(loc));
    act(() => result.current.openFile("src/a.ts"));
    routerCalls.back.mockImplementationOnce(() => undefined);
    act(() => result.current.up());
    act(() => result.current.up());
    expect(routerCalls.back).toHaveBeenCalledTimes(1);
    expect(routerCalls.replace).not.toHaveBeenCalled();
  });

  it("F5: a back that never changes the URL stops blocking after 500 ms", () => {
    jest.useFakeTimers();
    try {
      const { result } = renderHook();
      act(() => result.current.openChanges(loc));
      act(() => result.current.openFile("src/a.ts"));
      routerCalls.back.mockImplementationOnce(() => undefined);
      act(() => result.current.up());
      act(() => result.current.up());
      expect(routerCalls.back).toHaveBeenCalledTimes(1);
      act(() => {
        jest.advanceTimersByTime(500);
      });
      act(() => result.current.up());
      expect(routerCalls.back).toHaveBeenCalledTimes(2);
    } finally {
      jest.useRealTimers();
    }
  });

  it("F6: after the browser's Back then Forward, the in-app back still pops the entry below", () => {
    const { result } = renderHook();
    act(() => result.current.openChanges(loc));
    act(() => result.current.openFile("src/a.ts"));
    act(() => back());
    act(() => forward());
    act(() => result.current.up());
    expect(routerCalls.back).toHaveBeenCalledTimes(1);
    expect(result.current).toMatchObject({ changes: loc, file: undefined });
  });

  it("F7: a remounted home screen still pops the entries pushed before", () => {
    const first = renderHook();
    act(() => first.result.current.openChanges(loc));
    act(() => first.result.current.openFile("src/a.ts"));
    act(() => roots.splice(0).forEach((r) => r.unmount()));
    const { result } = renderHook();
    act(() => result.current.up());
    expect(routerCalls.back).toHaveBeenCalledTimes(1);
  });

  // #1956 T003: the Runs screen's address.
  describe("?runs=", () => {
    const place = locationId("loc-1");

    it("reads ?runs= from the page's URL, and writes it with the list as its parent", () => {
      loadPage({ runs: "loc-1" });
      const { result } = renderHook();
      expect(result.current).toMatchObject({ open: undefined, changes: undefined, runs: place });
      act(() => result.current.up());
      expect(result.current).toMatchObject({ runs: undefined });
    });

    it("pushes ?runs= from the list, and the in-app back returns to the list entry", () => {
      const { result } = renderHook();
      act(() => result.current.openRuns(place));
      expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/", params: { runs: "loc-1" } });
      expect(result.current).toMatchObject({ runs: place });
      act(() => result.current.up());
      expect(routerCalls.back).toHaveBeenCalled();
      expect(result.current).toMatchObject({ runs: undefined });
    });

    it("is exclusive with session and changes: a session or changes in the URL wins", () => {
      loadPage({ session: "a", runs: "loc-1" });
      expect(renderHook().result.current).toMatchObject({ open: a, runs: undefined });
      loadPage({ changes: "loc-1", runs: "loc-2" });
      expect(renderHook().result.current).toMatchObject({ changes: place, runs: undefined });
    });

    it("opening a session from it drops ?runs=", () => {
      loadPage({ runs: "loc-1" });
      const { result } = renderHook();
      act(() => result.current.go(a));
      expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/", params: { session: "a" } });
    });
  });

  it("the session behind Changes can be switched or end without closing them (#2381 M5.5)", () => {
    const { result } = renderHook();
    act(() => result.current.go(a));
    act(() => result.current.openChanges(loc));
    act(() => result.current.switchSession(a));
    expect(result.current).toMatchObject({ open: a, changes: loc });
    act(() => result.current.leaveSession());
    expect(result.current).toMatchObject({ open: undefined, changes: loc });
  });
});
