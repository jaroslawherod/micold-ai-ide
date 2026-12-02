// Quick switcher matching and its shortcut (#2061 US4 scenario 2, FR-040), in the web project.
import { renderHook } from "@testing-library/react-native";
import { buildFixture } from "@micold/protocol/mock";
import { filterEntries, switcherEntries } from "../../src/features/navigation/matches";
import { useSwitcherShortcut } from "../../src/features/navigation/QuickSwitcher";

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
