// 2174 T007 (US1 scenarios 1-3, 6, 7; FR-001, FR-004, FR-035): the Overview as a triage board whose
// cards open their worktree's Changes and whose session lines open their session.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { SessionId } from "@micold/protocol";
import { Overview } from "../../src/features/overview/Overview";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import type { LocationRowModel } from "../../src/features/sidebar/store";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

async function board(mock = createMockApi()) {
  const opened: SessionId[] = [];
  const changes: LocationRowModel[] = [];
  const addProject = jest.fn();
  const newSession = jest.fn();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Overview wide estimatedWidth={1000} onOpenSession={(id) => opened.push(id)} onOpenChanges={(row) => changes.push(row)} onAddProject={addProject} onNewSession={newSession} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, opened, changes, addProject, newSession };
}

type Host = { props: { testID?: string; accessibilityLabel?: string } };
/** Group headers and card labels in board order: the grid's children. */
const order = (): string[] =>
  (screen.getByTestId("overview-grid").children as unknown as Host[]).map((n) => (n.props.testID === "overview-card" ? n.props.accessibilityLabel! : n.props.testID!));

describe("Overview triage board", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
  });
  afterEach(() => jest.restoreAllMocks());

  it("shows the counts on top and the groups in order needs you, errors, working, idle", async () => {
    await board();
    // The mock's 60 sessions (and four more on one worktree) cycle working, waiting, idle, error, stopped, two per worktree: every
    // card holds a waiting, error or working session, so no card sits in idle and its group is omitted.
    expect(screen.getByTestId("triage-counts")).toHaveTextContent(/Needs you: 13.*Errors: 12.*Working: 14.*Idle: 25/);
    const groups = order().filter((x) => x.startsWith("triage-group-"));
    expect(groups).toEqual(["triage-group-needs-you", "triage-group-errors", "triage-group-working"]);
    expect(screen.getAllByTestId("overview-card")).toHaveLength(30);
  });

  it("opens a session from its line and the worktree's Changes from the card", async () => {
    const { opened, changes } = await board();
    const line = screen.getAllByTestId("overview-session")[0]!;
    await act(async () => fireEvent.press(line));
    expect(opened).toHaveLength(1);
    const card = screen.getAllByTestId("overview-card-open")[0]!;
    await act(async () => fireEvent.press(card));
    expect(changes).toHaveLength(1);
    expect(opened).toHaveLength(1);
  });

  it("makes every card and line a focusable button with a name", async () => {
    await board();
    for (const el of [...screen.getAllByTestId("overview-card-open"), ...screen.getAllByTestId("overview-session")]) {
      expect(el.props.accessibilityRole ?? el.props.role).toBe("button");
      expect(el.props.accessibilityLabel).toBeTruthy();
      expect(el.props.focusable).toBe(true);
    }
    expect(screen.getAllByRole("button", { name: /^Open project-11 \/ default worktree changes$/ })).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Open session 1, Working" })).toBeTruthy();
  });

  it("moves a session between groups on a snapshot update, without remounting its line", async () => {
    const { mock } = await board();
    const snap = await mock.api.orchestrator.getSnapshot();
    // Worktree 1 holds session 1 (working) and session 2 (waiting): it starts in needs-you.
    const label = "project-11: default worktree, 2 sessions";
    expect(order().indexOf(label)).toBeLessThan(order().indexOf("triage-group-errors"));
    const line = screen.getByRole("button", { name: "Open session 1, Working" });
    await act(async () => mock.control.pushChange({ kind: "session-state", sessionId: snap.sessions[1]!.id, state: "idle" }));
    const now = order();
    expect(now.indexOf(label)).toBeGreaterThan(now.indexOf("triage-group-working"));
    expect(screen.getByTestId("triage-counts")).toHaveTextContent(/Needs you: 12/);
    expect(screen.getByRole("button", { name: "Open session 1, Working" })).toBe(line);
  });

  it("shows an empty state with Add project and New session, counts 0, when there are no sessions", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.api.orchestrator.getSnapshot = async () => ({ ...snap, sessions: [] });
    const { addProject, newSession } = await board(mock);
    expect(screen.getByTestId("triage-counts")).toHaveTextContent(/Needs you: 0.*Errors: 0.*Working: 0.*Idle: 0/);
    expect(screen.getByText("No sessions yet.")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Add project" })));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "New session" })));
    expect(addProject).toHaveBeenCalled();
    expect(newSession).toHaveBeenCalled();
  });

  it("notes an offline daemon's sessions, left out of the counts", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.control.pushChange({ kind: "daemon-status", daemonId: snap.daemons[1]!.id, status: "offline" });
    await board(mock);
    expect(screen.getByTestId("triage-counts")).toHaveTextContent(/Needs you: 7/);
    expect(screen.getByTestId("triage-offline")).toHaveTextContent("30 sessions on offline daemons are not counted.");
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await board();
    expect(screen.getByTestId("triage-counts")).toHaveTextContent(/Czekają na ciebie: 13/);
  });
});

describe("Overview idle group", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists a card with only idle and stopped sessions last, under Idle", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.control.pushBatch([
      { kind: "session-state", sessionId: snap.sessions[0]!.id, state: "stopped" },
      { kind: "session-state", sessionId: snap.sessions[1]!.id, state: "idle" },
    ]);
    await board(mock);
    const now = order();
    expect(now.slice(-2)).toEqual(["triage-group-idle", "project-11: default worktree, 2 sessions"]);
  });
});
