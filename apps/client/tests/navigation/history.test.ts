/** @jest-environment jsdom */
// Back/Forward over opened sessions (#2061 T087, T088): browser history entries `?session=<id>`.
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { sessionId } from "@micold/protocol";
import { searchWith, sessionFromSearch, useSessionHistory } from "../../src/features/navigation/history";

const a = sessionId("a");
const b = sessionId("b");

describe("session in the URL", () => {
  it("reads and writes the session parameter, keeping the others", () => {
    expect(sessionFromSearch("?x=1&session=a")).toBe(a);
    expect(sessionFromSearch("")).toBeUndefined();
    expect(searchWith("?x=1", b)).toBe("?x=1&session=b");
    expect(searchWith("?session=a&x=1", undefined)).toBe("?x=1");
    expect(searchWith("?session=a", undefined)).toBe("");
  });
});

/** Renders the hook in react-dom; `result.current` is its latest value. */
function renderHook() {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  const result = {} as { current: ReturnType<typeof useSessionHistory> };
  function Probe() {
    result.current = useSessionHistory();
    return null;
  }
  act(() => createRoot(document.createElement("div")).render(createElement(Probe)));
  return { result };
}

describe("useSessionHistory", () => {
  beforeEach(() => window.history.replaceState(null, "", "/"));

  it("opens the session the page's URL names, without taking focus", () => {
    window.history.replaceState(null, "", "/?session=a");
    const { result } = renderHook();
    expect(result.current.open).toBe(a);
    expect(result.current.fromHistory).toBe(true);
  });

  it("pushes an entry per opened session, and Back/Forward reopen them from history", () => {
    const { result } = renderHook();
    const start = window.history.length;
    act(() => result.current.go(a));
    act(() => result.current.go(b));
    expect(window.location.search).toBe("?session=b");
    expect(window.history.length).toBe(start + 2);
    expect(result.current).toMatchObject({ open: b, fromHistory: false });
    act(() => result.current.go(b));
    expect(window.history.length).toBe(start + 2);

    act(() => {
      window.history.replaceState(null, "", "/?session=a");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    expect(result.current).toMatchObject({ open: a, fromHistory: true });
    act(() => {
      window.history.replaceState(null, "", "/");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    expect(result.current).toMatchObject({ open: undefined, fromHistory: true });
  });

  it("opening the same session again by hand gives focus back to it", () => {
    window.history.replaceState(null, "", "/?session=a");
    const { result } = renderHook();
    act(() => result.current.go(a));
    expect(result.current).toMatchObject({ open: a, fromHistory: false });
  });
});
