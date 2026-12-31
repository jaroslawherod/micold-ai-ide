// #1736 M3 (US1, FR-004, FR-005, SC-001): a viewer is offered no app-wide changing entry point. The
// sidebar mounts no setup tag (so no `openSetup` stream), no new session, worktree, project or setup
// entry; the shell has no New session FAB and Alt+N does nothing; the changes view shows diffs with
// no review control; Settings shows the read-only notice in place of its sections. Each has an
// owner contrast, and a role change shows or hides the controls in place.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { locationId, type CallerRole, type Location, type Project } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import Index from "../../../../app/(app)/sessions";
import Settings from "../../../../app/(app)/settings";
import { RunsView } from "../../../../src/features/coordination/runs/RunsView";
import { ChangesView } from "../../../../src/features/review/ChangesView";
import { SettingsPage } from "../../../../src/features/platform/settings/SettingsPage";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { loadPage } from "../../../support/mockRouter";
import { renderWithApi } from "../../../support/renderWithApi";
import { expandTree } from "../../../support/sidebar";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
// The shell registers its shortcut handlers here: what Alt+N would run is the `newSession` entry.
const mockShortcuts: { handlers: Record<string, (() => void) | undefined> } = { handlers: {} };
jest.mock("../../../../src/platform/shortcuts", () => {
  const actual = jest.requireActual("../../../../src/platform/shortcuts");
  return {
    ...actual,
    useShortcuts: (handlers: Record<string, (() => void) | undefined>) => {
      mockShortcuts.handlers = handlers;
    },
  };
});
jest.setTimeout(20_000);

const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
const CHANGERS: CallerRole[] = ["owner", "operator"];
const READERS: CallerRole[] = ["viewer", "unknown"];

function mockAs(role: CallerRole) {
  const mock = createMockApi();
  mock.control.setRole(role);
  return mock;
}

async function mount(ui: React.ReactElement, mock: ReturnType<typeof createMockApi>) {
  const { view } = renderWithApi(ui, mock);
  await view;
  await act(async () => {});
  await act(async () => {});
}

beforeEach(() => {
  dims.mockReturnValue({ width: 1280, height: 900, scale: 1, fontScale: 1 });
  loadPage();
  localeStore.getState().setLocale("en");
  mockShortcuts.handlers = {};
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
});

describe("a viewer's sidebar", () => {
  const sidebar = (
    <SnapshotProvider>
      <Sidebar />
    </SnapshotProvider>
  );

  it.each(READERS)("mounts no setup tag and sends no openSetup for %s, and offers no new session, worktree, project or setup entry", async (role) => {
    const mock = mockAs(role);
    const open = jest.spyOn(mock.api.orchestrator, "openSetup");
    await mount(sidebar, mock);
    await expandTree();
    expect(screen.getAllByTestId("location-row").length).toBeGreaterThan(0);
    expect(open).not.toHaveBeenCalled();
    for (const id of ["location-setup", "location-new-session", "new-worktree-action", "project-actions", "add-project-action"]) expect(screen.queryByTestId(id)).toBeNull();
  });

  it.each(CHANGERS)("keeps the setup stream and every entry point for %s", async (role) => {
    const mock = mockAs(role);
    const open = jest.spyOn(mock.api.orchestrator, "openSetup");
    await mount(sidebar, mock);
    await expandTree();
    expect(open).toHaveBeenCalled();
    expect(screen.getAllByTestId("location-new-session").length).toBeGreaterThan(0);
    expect(screen.getAllByTestId("new-worktree-action").length).toBeGreaterThan(0);
    expect(screen.getAllByTestId("project-actions").length).toBeGreaterThan(0);
    expect(screen.getByTestId("add-project-action")).toBeTruthy();
  });

  it("shows the entry points when the viewer is raised, and hides them again on a demotion, in place", async () => {
    const mock = mockAs("viewer");
    await mount(sidebar, mock);
    await expandTree();
    expect(screen.queryByTestId("add-project-action")).toBeNull();
    await act(async () => mock.control.setRole("operator"));
    await expandTree();
    expect(screen.getByTestId("add-project-action")).toBeTruthy();
    expect(screen.getAllByTestId("location-new-session").length).toBeGreaterThan(0);
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("add-project-action")).toBeNull();
    expect(screen.queryByTestId("location-new-session")).toBeNull();
  });
});

describe("a viewer's shell", () => {
  it.each(READERS)("has no New session FAB or Add project, and Alt+N runs nothing, for %s", async (role) => {
    await mount(<Index />, mockAs(role));
    expect(screen.getByTestId("drawer")).toBeTruthy();
    for (const id of ["new-session-fab", "add-project-action"]) expect(screen.queryByTestId(id)).toBeNull();
    expect(mockShortcuts.handlers.newSession).toBeUndefined();
    // What stays: the shell and its other shortcuts.
    expect(mockShortcuts.handlers.sheet).toBeDefined();
  });

  it.each(CHANGERS)("keeps the New session FAB and Alt+N for %s", async (role) => {
    await mount(<Index />, mockAs(role));
    expect(screen.getByTestId("new-session-fab")).toBeTruthy();
    expect(mockShortcuts.handlers.newSession).toBeDefined();
  });

  it("brings the FAB and the shortcut back when the viewer is raised, without a remount", async () => {
    const mock = mockAs("viewer");
    await mount(<Index />, mock);
    expect(screen.queryByTestId("new-session-fab")).toBeNull();
    await act(async () => mock.control.setRole("owner"));
    expect(screen.getByTestId("new-session-fab")).toBeTruthy();
    expect(mockShortcuts.handlers.newSession).toBeDefined();
  });
});

describe("a viewer's other New session entry points", () => {
  it.each(READERS)("the Settings route registers no Alt+N and mounts no dialog for %s", async (role) => {
    await mount(<Settings />, mockAs(role));
    expect(mockShortcuts.handlers.newSession).toBeUndefined();
    expect(mockShortcuts.handlers.sheet).toBeDefined();
  });

  it.each(CHANGERS)("the Settings route keeps Alt+N for %s", async (role) => {
    await mount(<Settings />, mockAs(role));
    expect(mockShortcuts.handlers.newSession).toBeDefined();
  });

  it("closes a New session dialog the Settings route opened when the owner is demoted", async () => {
    const mock = mockAs("owner");
    await mount(<Settings />, mock);
    await act(async () => mockShortcuts.handlers.newSession?.());
    expect(screen.getByTestId("new-session-dialog")).toBeTruthy();
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("new-session-dialog")).toBeNull();
  });

  it("closes the home page's New session dialog when the owner is demoted, and does not bring it back when raised", async () => {
    const mock = mockAs("owner");
    await mount(<Index />, mock);
    await act(async () => fireEvent.press(screen.getByTestId("new-session-fab")));
    expect(screen.getByTestId("new-session-dialog")).toBeTruthy();
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("new-session-dialog")).toBeNull();
    await act(async () => mock.control.setRole("owner"));
    expect(screen.queryByTestId("new-session-dialog")).toBeNull();
  });

  it.each(READERS)("the narrow home page has no floating New session button for %s", async (role) => {
    dims.mockReturnValue({ width: 400, height: 800, scale: 1, fontScale: 1 });
    await mount(<Index />, mockAs(role));
    expect(screen.queryByTestId("new-session-fab")).toBeNull();
  });

  it.each(READERS)("the Overview's empty state offers no New session or Add project for %s", async (role) => {
    const mock = mockAs(role);
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.api.orchestrator.getSnapshot = async () => ({ ...snap, sessions: [] });
    await mount(<Index />, mock);
    expect(screen.getByText("No sessions yet.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "New session" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Add project" })).toBeNull();
  });

  describe("the Runs screen's empty state", () => {
    async function runs(mock: ReturnType<typeof createMockApi>) {
      const snap = await mock.api.orchestrator.getSnapshot();
      const empty = locationId("d1-p1-l1");
      const location = snap.locations.find((l) => l.id === empty)!;
      const project = snap.projects.find((p) => p.id === location.projectId)!;
      await mount(
        <SnapshotProvider>
          <RunsView project={project} location={location} onBack={jest.fn()} onOpenSession={jest.fn()} />
        </SnapshotProvider>,
        mock,
      );
      for (const s of snap.sessions.filter((x) => x.locationId === empty)) await act(async () => mock.control.pushChange({ kind: "remove", entity: { type: "session", id: s.id } }));
    }

    it.each(READERS)("has no New session button for %s", async (role) => {
      await runs(mockAs(role));
      expect(screen.getByTestId("runs-empty")).toBeTruthy();
      expect(screen.queryByTestId("runs-new-session")).toBeNull();
    });

    it("closes its New session dialog when the owner is demoted", async () => {
      const mock = mockAs("owner");
      await runs(mock);
      await act(async () => fireEvent.press(screen.getByTestId("runs-new-session")));
      expect(screen.getByTestId("new-session-dialog")).toBeTruthy();
      await act(async () => mock.control.setRole("viewer"));
      expect(screen.queryByTestId("new-session-dialog")).toBeNull();
    });
  });
});

describe("a demoted owner's sidebar", () => {
  it("closes an open sidebar dialog on a demotion", async () => {
    const mock = mockAs("owner");
    await mount(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
      mock,
    );
    await expandTree();
    await act(async () => fireEvent.press(screen.getByTestId("add-project-action")));
    expect(screen.getByTestId("add-project-dialog")).toBeTruthy();
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("add-project-dialog")).toBeNull();
    await act(async () => mock.control.setRole("owner"));
    expect(screen.queryByTestId("add-project-dialog")).toBeNull();
  });
});

describe("a viewer's changes view", () => {
  const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
  const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature", isDefault: false } as unknown as Location;

  async function openDiff(role: CallerRole) {
    const mock = mockAs(role);
    // A draft, so the review drawer's toggle exists for who may review.
    await mock.api.orchestrator.editReview(project.daemonId, project.id, worktree.id, { kind: "add", path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: "one" });
    await mount(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, mock);
    const row = screen.getAllByTestId("changed-file").find((r) => within(r).queryByText("src/app.ts") !== null)!;
    await act(async () => fireEvent.press(row));
    await act(async () => {});
    return mock;
  }

  it.each(READERS)("shows the diff with no review send, mark, drawer or line comment for %s", async (role) => {
    await openDiff(role);
    expect(screen.getAllByTestId("diff-hunk").length).toBeGreaterThan(0);
    for (const id of ["review-send", "review-mark", "review-unmark", "review-drawer-toggle", "diff-comment-line", "review-comment"]) expect(screen.queryByTestId(id)).toBeNull();
  });

  it.each(CHANGERS)("keeps the review controls for %s", async (role) => {
    await openDiff(role);
    expect(screen.getByTestId("review-send")).toBeTruthy();
    expect(screen.getByTestId("review-mark")).toBeTruthy();
    expect(screen.getByTestId("review-drawer-toggle")).toBeTruthy();
    expect(screen.getAllByTestId("diff-comment-line").length).toBeGreaterThan(0);
  });
});

describe("a viewer's Settings page", () => {
  const page = (
    <SnapshotProvider>
      <SettingsPage section="integrations" onSection={jest.fn()} onBack={jest.fn()} />
    </SnapshotProvider>
  );

  it("shows no notice while the role is not known yet, and no section either", async () => {
    await mount(page, mockAs("unknown"));
    expect(screen.queryByTestId("read-only-notice")).toBeNull();
    expect(screen.queryByTestId("settings-body-integrations")).toBeNull();
    expect(screen.queryByTestId("settings-index")).toBeNull();
  });

  it("shows the read-only notice in place of every section for a viewer", async () => {
    const role = "viewer";
    await mount(page, mockAs(role));
    expect(screen.getByTestId("read-only-notice")).toBeTruthy();
    expect(screen.getByTestId("settings-back")).toBeTruthy();
    for (const id of ["account", "appearance", "projects", "integrations", "tokens"]) expect(screen.queryByTestId(`settings-body-${id}`, { includeHiddenElements: true })).toBeNull();
    expect(screen.queryByTestId(/^settings-panel-/, { includeHiddenElements: true })).toBeNull();
    expect(screen.queryByTestId("settings-index")).toBeNull();
  });

  it("shows a viewer Projects read only: the repositories with the harness marked and no control (#2778 US12 s6)", async () => {
    await mount(page, mockAs("viewer"));
    const body = await screen.findByTestId("settings-viewer-projects");
    const groups = await within(body).findAllByTestId(/^project-repositories-/);
    expect(groups.length).toBeGreaterThan(0);
    expect(within(body).getAllByTestId(/^project-repository-harness-/).length).toBe(groups.length);
    // The one button is a flow's Read again, which only reads (#3061: every role has it).
    await within(body).findAllByTestId(/^project-flow-.*-again$/);
    expect(within(body).queryAllByRole("button").filter((b) => !/^project-flow-.*-again$/.test(b.props.testID))).toHaveLength(0);
    expect(within(body).queryAllByRole("textbox")).toHaveLength(0);
    expect(within(body).queryByTestId(/^project-group-(token|git|jira|prompt|mcp|env|placements)-/)).toBeNull();
  });

  it.each(CHANGERS)("shows the sections, not the notice, for %s", async (role) => {
    await mount(page, mockAs(role));
    expect(screen.queryByTestId("read-only-notice")).toBeNull();
    expect(screen.getByTestId("settings-body-integrations")).toBeTruthy();
    expect(screen.getByTestId("settings-index")).toBeTruthy();
  });

  it("swaps the notice for the sections when the viewer is raised, in place", async () => {
    const mock = mockAs("viewer");
    await mount(page, mock);
    expect(screen.getByTestId("read-only-notice")).toBeTruthy();
    await act(async () => mock.control.setRole("owner"));
    expect(screen.queryByTestId("read-only-notice")).toBeNull();
    expect(screen.getByTestId("settings-body-integrations")).toBeTruthy();
  });
});
