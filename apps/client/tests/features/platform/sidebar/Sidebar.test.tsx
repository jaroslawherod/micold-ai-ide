// The sidebar tree (2174 T099; US6 scenarios 3, 5, 6, 8; FR-020, FR-023, FR-024): the filter, a
// project row's icon button and overflow menu, the Changes badge, and the tree's order for Alt+Up/Down.
import React, { useState } from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { daemonId, locationId, type Location, type LocationId } from "@micold/protocol";
import { buildFixture, createMockApi } from "@micold/protocol/mock";
import { Sidebar, SidebarFilter } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { neighbourSession } from "../../../../src/features/platform/navigation/matches";
import { localeStore } from "../../../../src/i18n/localeStore";
import { resetSidebarState, usePickedWorktree } from "../../../../src/features/platform/sidebar/sidebarState";
import { renderWithApi } from "../../../support/renderWithApi";

function Harness({ onOpenChanges, onOpenRuns }: { onOpenChanges?: () => void; onOpenRuns?: (id: LocationId) => void }) {
  const [filter, setFilter] = useState("");
  return (
    <SnapshotProvider>
      <SidebarFilter value={filter} onChange={setFilter} />
      <Sidebar filter={filter} onOpenChanges={onOpenChanges} onOpenRuns={onOpenRuns} />
    </SnapshotProvider>
  );
}

async function shown(onOpenChanges?: () => void, mock = createMockApi(), onOpenRuns?: (id: LocationId) => void) {
  const { view } = renderWithApi(<Harness onOpenChanges={onOpenChanges} onOpenRuns={onOpenRuns} />, mock);
  await view;
  await act(async () => {});
}

const names = (id: string) => screen.queryAllByTestId(id).map((r) => r.props.accessibilityLabel as string);

describe("Sidebar tree", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    resetSidebarState();
  });

  it("lists no coordinators: they have the desk (#2989 FR-013)", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.createCoordinator("alpha", ["remote:github.com/acme-org/app"]);
    await shown(undefined, mock);
    expect(screen.queryByTestId("coordinator-row-alpha")).toBeNull();
    expect(screen.queryByText("alpha")).toBeNull();
  });

  it("nests worktrees under their parent: 3 and 4 under feature-2, the unlisted parent's 5 under main", async () => {
    await shown();
    // Default: daemons, projects and `default` rows open; feature-2 closed.
    expect(names("location-row").slice(0, 3)).toEqual(["default worktree, branch main", "feature-2, branch feature/2", "feature-5, branch feature/5"]);
    const f2 = screen.getAllByTestId("location-row")[1]!;
    expect(f2.props["aria-level"]).toBe(4);
    expect(screen.getAllByTestId("location-row")[2]!.props["aria-level"]).toBe(4);
    await act(async () => fireEvent(f2, "keyDown", { nativeEvent: { key: "ArrowRight" }, preventDefault: () => {} }));
    expect(names("location-row").slice(0, 5)).toEqual(["default worktree, branch main", "feature-2, branch feature/2", "feature-3, branch feature/3", "feature-4, branch feature/4", "feature-5, branch feature/5"]);
    expect(screen.getAllByTestId("location-row")[2]!.props["aria-level"]).toBe(5);
  });

  it("filters to matches and their ancestors, says when nothing matches, and restores the tree when cleared", async () => {
    await shown();
    const before = names("location-row");
    await act(async () => fireEvent.changeText(screen.getByTestId("sidebar-filter"), "FEATURE-3"));
    expect(names("location-row")).toEqual(Array(6).fill(0).flatMap(() => ["default worktree, branch main", "feature-2, branch feature/2", "feature-3, branch feature/3"]));
    expect(screen.getAllByTestId("project-header")).toHaveLength(6);
    await act(async () => fireEvent.changeText(screen.getByTestId("sidebar-filter"), "no such row"));
    expect(screen.getByText("No matches")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByLabelText("Clear the filter")));
    expect(names("location-row")).toEqual(before);
  });

  it("gives a project row a New worktree icon button and Setup and Forget in its overflow menu, its name unclipped", async () => {
    await shown();
    const project = screen.getAllByTestId("project-section")[0]!;
    expect(within(project).getByTestId("new-worktree-action").props.accessibilityLabel).toBe("New worktree in project-11");
    expect(within(project).getByTestId("project-header").props.numberOfLines).toBeUndefined();
    expect(screen.queryByTestId("forget-project-action")).toBeNull();
    await act(async () => fireEvent.press(within(project).getByTestId("project-actions")));
    expect(screen.getByTestId("project-setup-action")).toBeTruthy();
    expect(screen.getByTestId("forget-project-action")).toBeTruthy();
  });

  it("shows a Changes icon button on a worktree row that opens its Changes, and no Changes text line", async () => {
    const onOpenChanges = jest.fn();
    await shown(onOpenChanges);
    const row = screen.getAllByTestId("location-row")[0]!;
    await act(async () => fireEvent.press(within(row).getByTestId("location-changes")));
    expect(onOpenChanges).toHaveBeenCalledWith(expect.objectContaining({ key: "d1/d1-p1/d1-p1-l1" }));
    expect(within(row).getByLabelText("Show changes of default worktree")).toBeTruthy();
    expect(screen.queryByText("Changes")).toBeNull();
  });

  // 2310 T008 (FR-001, FR-002, FR-003): the New session action of a worktree row.
  describe("New session action", () => {
    const rowOf = (name: string) => screen.getAllByTestId("location-row").find((r) => (r.props.accessibilityLabel as string).startsWith(name))!;
    const withStatus = async (id: string, status: Location["status"]) => {
      const mock = createMockApi();
      const snap = await mock.api.orchestrator.getSnapshot();
      mock.control.pushChange({ kind: "upsert", entity: { type: "location", value: { ...snap.locations.find((l) => l.id === locationId(id))!, status } } });
      return mock;
    };

    it("is on every live worktree row, the project's Default row too, named for its worktree, before Changes", async () => {
      await shown(jest.fn());
      const rows = screen.getAllByTestId("location-row");
      for (const row of rows) expect(within(row).getByTestId("location-new-session")).toBeTruthy();
      expect(within(rowOf("default worktree")).getByLabelText("New session in default worktree")).toBeTruthy();
      expect(within(rowOf("feature-2")).getByLabelText("New session in feature-2")).toBeTruthy();
      const order = (id: string) => JSON.stringify(screen.toJSON()).indexOf(`"testID":"${id}"`);
      expect(order("location-new-session")).toBeLessThan(order("location-changes"));
      expect(within(rowOf("feature-2")).getByTestId("location-new-session").props.focusable).toBe(false);
    });

    it("is on a locked worktree's row", async () => {
      await shown(undefined, await withStatus("d1-p1-l2", "locked"));
      expect(within(rowOf("feature-2")).getByTestId("location-new-session")).toBeTruthy();
    });

    it.each(["missing", "prunable"] as const)("is not on a %s worktree's row", async (status) => {
      await shown(undefined, await withStatus("d1-p1-l2", status));
      expect(within(rowOf("feature-2")).queryByTestId("location-new-session")).toBeNull();
      expect(within(rowOf("default worktree")).getByTestId("location-new-session")).toBeTruthy();
    });

    it("is not on the rows of an offline daemon, and goes when a daemon goes offline", async () => {
      const mock = createMockApi();
      await shown(undefined, mock);
      const before = screen.getAllByTestId("location-new-session").length;
      await act(async () => mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d1"), status: "offline" }));
      expect(screen.getAllByTestId("location-new-session").length).toBeLessThan(before);
      expect(within(rowOf("feature-2")).queryByTestId("location-new-session")).toBeNull();
    });

    it("opens the dialog on Details for that worktree, and Cancel closes it", async () => {
      await shown();
      await act(async () => fireEvent.press(within(rowOf("feature-2")).getByTestId("location-new-session")));
      const dialog = screen.getByTestId("new-session-dialog");
      expect(within(dialog).getByText("project-11 / feature-2")).toBeTruthy();
      expect(within(dialog).queryByTestId("new-session-next")).toBeNull();
      await act(async () => fireEvent.press(within(dialog).getByTestId("new-session-cancel")));
      expect(screen.queryByTestId("new-session-dialog")).toBeNull();
    });

    it("goes from Change and + New worktree… to the new-worktree dialog of that project (2310 FR-009)", async () => {
      await shown();
      await act(async () => fireEvent.press(within(rowOf("feature-2")).getByTestId("location-new-session")));
      await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
      await act(async () => fireEvent.press(screen.getByTestId("new-session-new-worktree")));
      expect(screen.queryByTestId("new-session-dialog")).toBeNull();
      expect(screen.getByTestId("new-worktree-dialog")).toBeTruthy();
    });
  });

  // #1956 T019 (US3 scenarios 1-3; FR-007, FR-006): the parallel-count badge on a worktree row.
  describe("parallel-count badge", () => {
    const rowOf = (name: string) => screen.getAllByTestId("location-row").find((r) => (r.props.accessibilityLabel as string).startsWith(name))!;

    it("is on a row at two or more running sessions, the Default row too, and not at one or none", async () => {
      await shown(undefined, createMockApi(), jest.fn());
      // feature-2 (l2): two working, one waiting; default (l1): one working, one waiting.
      expect(within(rowOf("feature-2")).getByTestId("location-runs").props.accessibilityLabel).toBe("Open runs, 3 running in parallel");
      expect(within(rowOf("default worktree")).getByTestId("location-runs").props.accessibilityLabel).toBe("Open runs, 2 running in parallel");
      // feature-5 (l5): an error and a stopped session; no badge.
      expect(within(rowOf("feature-5")).queryByTestId("location-runs")).toBeNull();
    });

    it("hides the badge when the count drops to one", async () => {
      const mock = createMockApi();
      await shown(undefined, mock, jest.fn());
      const snap = await mock.api.orchestrator.getSnapshot();
      await act(async () => mock.control.pushChange({ kind: "session-state", sessionId: snap.sessions[0]!.id, state: "stopped" }));
      expect(within(rowOf("default worktree")).queryByTestId("location-runs")).toBeNull();
    });

    it("opens Runs for the row's worktree without selecting the row, out of the tab order", async () => {
      const onOpenRuns = jest.fn();
      await shown(undefined, createMockApi(), onOpenRuns);
      const badge = within(rowOf("feature-2")).getByTestId("location-runs");
      expect(badge.props.focusable).toBe(false);
      await act(async () => fireEvent.press(badge));
      expect(onOpenRuns).toHaveBeenCalledWith("d1-p1-l2");
      expect(usePickedWorktree.getState().location).toBeUndefined();
    });

    it("does not count an offline daemon's sessions", async () => {
      const mock = createMockApi();
      await shown(undefined, mock, jest.fn());
      await act(async () => mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d1"), status: "offline" }));
      expect(within(rowOf("feature-2")).queryByTestId("location-runs")).toBeNull();
    });
  });

  it("keeps the row's buttons out of the tab order", async () => {
    await shown(jest.fn());
    const project = screen.getAllByTestId("project-section")[0]!;
    expect(within(project).getByTestId("new-worktree-action").props.focusable).toBe(false);
    expect(within(screen.getAllByTestId("location-row")[0]!).getByTestId("location-changes").props.focusable).toBe(false);
    expect([...screen.getAllByTestId("location-row"), ...screen.getAllByTestId("session-row")].filter((r) => r.props.tabIndex === 0)).toHaveLength(0);
    expect(screen.getAllByTestId("daemon-row")[0]!.props.tabIndex).toBe(0);
  });

  it("opens a row with its chevron, names a daemon's status, and keeps the expansion while filtering", async () => {
    await shown();
    const f2 = () => screen.getAllByTestId("location-row")[1]!;
    await act(async () => fireEvent.press(within(f2()).getByTestId("tree-toggle", { includeHiddenElements: true })));
    expect(f2().props.accessibilityState).toMatchObject({ expanded: true });
    expect(screen.getAllByTestId("daemon-row")[0]!.props.accessibilityLabel).toBe("workstation, Online");
    await act(async () => fireEvent.changeText(screen.getByTestId("sidebar-filter"), "feature"));
    // Left on a forced-open row under a filter changes nothing that comes back after it.
    await act(async () => fireEvent(screen.getAllByTestId("project-section")[0]!, "keyDown", { nativeEvent: { key: "ArrowLeft" }, preventDefault: () => {} }));
    await act(async () => fireEvent.changeText(screen.getByTestId("sidebar-filter"), ""));
    expect(screen.getAllByTestId("project-section")[0]!.props.accessibilityState).toMatchObject({ expanded: true });
    expect(f2().props.accessibilityState).toMatchObject({ expanded: true });
  });

  it("steps Alt+Up/Down through sessions in the tree's order", () => {
    const snap = buildFixture();
    // Move feature-3 (l3) under feature-5 (l5): the order is l1, l2, l4, l5, l3.
    const moved = { ...snap, locations: snap.locations.map((l) => (l.id === "d1-p1-l3" ? { ...l, parentId: "d1-p1-l5" as never } : l)) };
    expect(neighbourSession(moved, "d1-p1-l2-s6" as never, 1)).toBe("d1-p1-l4-s1");
    expect(neighbourSession(moved, "d1-p1-l5-s2" as never, 1)).toBe("d1-p1-l3-s1");
    const reordered = { ...snap, locations: [...snap.locations] };
    // l3 nests under l2, so it follows l2's sessions even when listed before l2.
    const i3 = reordered.locations.findIndex((l) => l.id === "d1-p1-l3");
    const [l3] = reordered.locations.splice(i3, 1);
    reordered.locations.splice(1, 0, l3!);
    expect(neighbourSession(reordered, "d1-p1-l2-s6" as never, 1)).toBe("d1-p1-l3-s1");
    expect(neighbourSession(reordered, "d1-p1-l1-s2" as never, 1)).toBe("d1-p1-l2-s1");
  });
});
