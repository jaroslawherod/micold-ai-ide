// Quick switcher matching and its shortcut (#2061 US4 scenario 2, FR-040), in the web project.
import { renderHook } from "@testing-library/react-native";
import { buildFixture } from "@micold/protocol/mock";
import { breadcrumb, filterEntries, neighbourSession, switcherEntries } from "../../src/features/navigation/matches";
import { useSessionStepShortcut, useSwitcherShortcut } from "../../src/features/navigation/QuickSwitcher";

describe("switcher matching", () => {
  const entries = switcherEntries(buildFixture(), (s) => s.name || "untitled");

  it("lists every session as project / worktree / session", () => {
    expect(entries.length).toBe(buildFixture().sessions.length);
    expect(entries[0]!.label).toMatch(/^workstation \/ project-\d+ \/ main \/ /);
  });

  it("leaves the daemon out with a single daemon", () => {
    const one = buildFixture();
    one.daemons = one.daemons.slice(0, 1);
    expect(switcherEntries(one, (s) => s.name)[0]!.label).toMatch(/^project-\d+ \/ main \/ /);
  });

  it("keeps entries holding every typed word, in any case", () => {
    const hits = filterEntries(entries, "  FEATURE-2   project-11 ");
    expect(hits.length).toBeGreaterThan(0);
    for (const h of hits) expect(h.label).toMatch(/^workstation \/ project-11 \/ feature-2 \//);
    expect(filterEntries(entries, "")).toEqual(entries);
    expect(filterEntries(entries, "no-such-name")).toEqual([]);
  });
});

describe("useSwitcherShortcut", () => {
  it("opens on Ctrl+K or Cmd+K only", async () => {
    const onOpen = jest.fn();
    const { unmount } = await renderHook(() => useSwitcherShortcut(onOpen));
    const press = (init: KeyboardEventInit) => document.dispatchEvent(new KeyboardEvent("keydown", init));
    press({ key: "k", ctrlKey: true });
    press({ key: "K", metaKey: true });
    press({ key: "k" });
    press({ key: "k", ctrlKey: true, shiftKey: true });
    expect(onOpen).toHaveBeenCalledTimes(2);
    const taken = new KeyboardEvent("keydown", { key: "k", ctrlKey: true, cancelable: true });
    taken.preventDefault();
    document.dispatchEvent(taken);
    expect(onOpen).toHaveBeenCalledTimes(2);
    await unmount();
    press({ key: "k", ctrlKey: true });
    expect(onOpen).toHaveBeenCalledTimes(2);
  });
});

describe("sidebar order moves (#2061 T089) and breadcrumb (T090)", () => {
  const fixture = buildFixture();
  const ids = switcherEntries(fixture, (s) => s.name).map((e) => e.session.id);

  it("steps to the next and previous session, from the Overview to either end, and stops at the ends", () => {
    expect(neighbourSession(fixture, undefined, 1)).toBe(ids[0]);
    expect(neighbourSession(fixture, undefined, -1)).toBe(ids[ids.length - 1]);
    expect(neighbourSession(fixture, ids[0], 1)).toBe(ids[1]);
    expect(neighbourSession(fixture, ids[1], -1)).toBe(ids[0]);
    expect(neighbourSession(fixture, ids[0], -1)).toBeUndefined();
    expect(neighbourSession(fixture, ids[ids.length - 1], 1)).toBeUndefined();
  });

  it("names the session's place without the session", () => {
    expect(breadcrumb(fixture, ids[0]!)).toMatch(/^workstation \/ project-\d+ \/ main$/);
    expect(breadcrumb(fixture, "gone" as never)).toBeUndefined();
  });

  it("Alt+ArrowDown and Alt+ArrowUp step; other keys do not", async () => {
    const onStep = jest.fn();
    const { unmount } = await renderHook(() => useSessionStepShortcut(onStep));
    const press = (init: KeyboardEventInit) => document.dispatchEvent(new KeyboardEvent("keydown", init));
    press({ key: "ArrowDown", altKey: true });
    press({ key: "ArrowUp", altKey: true });
    press({ key: "ArrowDown" });
    press({ key: "ArrowDown", altKey: true, ctrlKey: true });
    press({ key: "x", altKey: true });
    expect(onStep.mock.calls).toEqual([[1], [-1]]);
    await unmount();
    press({ key: "ArrowDown", altKey: true });
    expect(onStep).toHaveBeenCalledTimes(2);
  });
});
