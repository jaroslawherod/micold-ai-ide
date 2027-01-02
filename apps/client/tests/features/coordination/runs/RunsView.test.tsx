// #1956 T008 (US1; FR-001, FR-002, FR-004, FR-008, FR-011, SC-005): the Runs screen over the mock fixture.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { locationId, type Snapshot } from "@micold/protocol";
import { RunsView } from "../../../../src/features/coordination/runs/RunsView";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import en from "../../../../src/i18n/en.json";
import pl from "../../../../src/i18n/pl.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

const RUNS = locationId("d1-p1-l2");

async function open(loc = RUNS, mock = createMockApi()) {
  const snap = await mock.api.orchestrator.getSnapshot();
  const location = snap.locations.find((l) => l.id === loc)!;
  const project = snap.projects.find((p) => p.id === location.projectId)!;
  const onOpenSession = jest.fn();
  const onBack = jest.fn();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <RunsView project={project} location={location} onBack={onBack} onOpenSession={onOpenSession} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, snap, onOpenSession, onBack };
}

const rows = (group: string) => within(screen.getByTestId(`runs-group-${group}`)).queryAllByTestId("run-row");

beforeEach(() => {
  localeStore.getState().setLocale("en");
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
});
afterEach(() => jest.restoreAllMocks());

describe("RunsView", () => {
  it("does not ask a viewer to start a session (#3547)", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.api.orchestrator.getSnapshot = async () => ({ ...snap, sessions: snap.sessions.filter((s) => s.locationId !== RUNS) });
    mock.control.setRole("viewer");
    await open(RUNS, mock);
    expect(screen.getByTestId("runs-empty")).toHaveTextContent(/Runs show here once a session is started in this worktree\./);
    expect(screen.getByTestId("runs-empty")).not.toHaveTextContent(/Start a session here/);
  });

  it("shows three sessions in each group for the fixture's worktree, errors marked", async () => {
    await open();
    expect(rows("running")).toHaveLength(3);
    expect(rows("notRunning")).toHaveLength(3);
    expect(screen.getByTestId("runs-group-running-title")).toHaveTextContent("Running in parallel (3)");
    expect(screen.getByTestId("runs-group-notRunning-title")).toHaveTextContent("Not running (3)");
    const states = within(screen.getByTestId("runs-group-notRunning")).getAllByTestId("state-text").map((n) => n.props.children);
    expect(states).toEqual(["Error", "Idle", "Stopped"]);
  });

  it("always shows the scope note (FR-008) and the worktree's title", async () => {
    await open();
    expect(screen.getByTestId("runs-scope")).toHaveTextContent(en["runs.scope"]);
    expect(screen.getByTestId("runs-title")).toHaveTextContent("Runs · project-11 / feature-2");
  });

  it("says nothing about sandbox state or provider history as content (SC-005)", async () => {
    for (const [id, text] of Object.entries(en).filter(([id]) => id.startsWith("runs.") && id !== "runs.scope")) expect([id, text]).not.toEqual([id, expect.stringMatching(/sandbox|provider|history/i)]);
    expect(en["runs.scope"]).toMatch(/not shown/);
  });

  it("names no sandbox state in the scope note: Kubernetes is the only runtime (#2492 FR-007)", () => {
    expect(en["runs.scope"]).not.toMatch(/sandbox/i);
    expect(pl["runs.scope"]).not.toMatch(/piaskownic/i);
  });

  it("calls back and opens a session from its row", async () => {
    const { onOpenSession, onBack } = await open();
    await fireEvent.press(rows("running")[0]!);
    expect(onOpenSession).toHaveBeenCalledTimes(1);
    await fireEvent.press(screen.getByTestId("runs-back"));
    expect(onBack).toHaveBeenCalled();
  });

  it("moves a row between the groups live when its state changes, and drops a vanished session", async () => {
    const { mock, snap } = await open();
    const working = snap.sessions.find((s) => s.locationId === RUNS && s.state === "working")!;
    await act(async () => mock.control.pushChange({ kind: "session-state", sessionId: working.id, state: "idle" }));
    expect(rows("running")).toHaveLength(2);
    expect(rows("notRunning")).toHaveLength(4);
    await act(async () => mock.control.pushChange({ kind: "remove", entity: { type: "session", id: working.id } }));
    expect(rows("notRunning")).toHaveLength(3);
    expect(screen.queryByTestId("runs-view")).toBeTruthy();
  });

  it("shows the empty state with a New session action for a worktree with no sessions", async () => {
    const mock = createMockApi();
    const empty = locationId("d1-p1-l1");
    const snap = await mock.api.orchestrator.getSnapshot();
    expect(snap.sessions.some((s) => s.locationId === empty)).toBe(true);
    await open(empty, mock);
    for (const s of snap.sessions.filter((x) => x.locationId === empty)) await act(async () => mock.control.pushChange({ kind: "remove", entity: { type: "session", id: s.id } }));
    expect(screen.getByTestId("runs-empty")).toHaveTextContent(/No runs in this worktree yet\./);
    expect(screen.getByTestId("runs-empty")).toHaveTextContent(/Start a session here/);
    await fireEvent.press(screen.getByTestId("runs-new-session"));
    await act(async () => {});
    expect(screen.getByTestId("new-session-dialog")).toBeTruthy();
  });

  it("names the default worktree without the word worktree", async () => {
    await open(locationId("d1-p1-l1"));
    expect(screen.getByTestId("runs-title")).toHaveTextContent("Runs · project-11 / default worktree");
  });

  it("renders every session of a worktree with about 50 sessions, as a scrolling column", async () => {
    const mock = createMockApi();
    const snap: Snapshot = await mock.api.orchestrator.getSnapshot();
    const base = snap.sessions.find((s) => s.locationId === RUNS)!;
    await open(RUNS, mock);
    for (let i = 0; i < 44; i += 1) await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...base, id: `x${i}` as never, name: `extra ${i}` } } }));
    expect(rows("running").length + rows("notRunning").length).toBeGreaterThanOrEqual(50);
  });
});
