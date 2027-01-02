// 2174 T007 (US1 scenarios 1-3, 6, 7; FR-001, FR-004, FR-035): the Overview as a triage board whose
// cards open their worktree's Changes and whose session lines open their session.
import React from "react";
import { AccessibilityInfo, StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { LocationId, SessionId } from "@micold/protocol";
import { WithBar } from "../../../support/bar";
import { useSessionFilter } from "../../../../src/features/platform/sidebar/sidebarState";
import { Overview } from "../../../../src/features/platform/overview/Overview";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import type { LocationRowModel } from "../../../../src/features/platform/sidebar/store";
import { localeStore } from "../../../../src/i18n/localeStore";
import { CARD_GAP } from "../../../../src/theme/layout";
import { openCoordinator } from "../../../../src/features/coordination/desk/address";
import { buildTheme } from "../../../../src/theme/buildTheme";
import { shape } from "../../../../src/theme/tokens.generated";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("../../../../src/features/coordination/desk/address", () => ({ ...jest.requireActual("../../../../src/features/coordination/desk/address"), openCoordinator: jest.fn() }));

async function board(mock = createMockApi()) {
  const opened: SessionId[] = [];
  const changes: LocationRowModel[] = [];
  const runs: LocationId[] = [];
  const addProject = jest.fn();
  const newSession = jest.fn();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <WithBar>
      <Overview
        wide
        estimatedWidth={1000}
        onOpenSession={(id) => opened.push(id)}
        onOpenChanges={(row) => changes.push(row)}
        onOpenRuns={(id) => runs.push(id)}
        onAddProject={addProject}
        onNewSession={newSession}
      />
      </WithBar>
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, opened, changes, runs, addProject, newSession };
}

/** The card of a worktree, by the start of its label. */
const cardOf = (label: string) => screen.getAllByTestId("overview-card").find((c) => (c.props.accessibilityLabel as string).startsWith(label))!;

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
    expect(screen.getByTestId("session-filters")).toHaveTextContent(/All 64.*Needs you 13.*Errors 12.*Working 14.*Idle 25/);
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
    expect(screen.getByTestId("session-filters")).toHaveTextContent(/Needs you 12/);
    expect(screen.getByRole("button", { name: "Open session 1, Working" })).toBe(line);
  });

  it("stacks each card under the shortest column once the heights are known, in the same order (3069 FR-206)", async () => {
    await board();
    const before = order();
    const children = () => screen.getByTestId("overview-grid").children as unknown as { props: { testID?: string; style?: unknown; onLayout?: unknown } }[];
    const style = (i: number) => StyleSheet.flatten(children()[i]!.props.style as never) as { position?: string; top?: number; start?: number };
    // Unmeasured, a card is as tall as its content, not as its row.
    expect(StyleSheet.flatten(screen.getByTestId("overview-grid").props.style)).toMatchObject({ flexDirection: "row", flexWrap: "wrap", alignItems: "flex-start" });
    const line = screen.getByRole("button", { name: "Open session 1, Working" });
    const layout = (height: number) => ({ nativeEvent: { layout: { x: 0, y: 0, width: 300, height } } });
    for (let i = 0; i < children().length; i += 1) {
      const node = screen.getByTestId("overview-grid").children[i] as never;
      // The first card is tall, the rest are short.
      await act(async () => void fireEvent(node, "layout", layout(i === 1 ? 400 : before[i]!.startsWith("triage-group-") ? 24 : 100)));
    }
    expect(order()).toEqual(before);
    expect(screen.getByRole("button", { name: "Open session 1, Working" })).toBe(line);
    // Three columns of 1000 px: the fourth card goes under the second, not under the tall first one.
    expect(style(1)).toMatchObject({ position: "absolute", start: 0 });
    expect(style(2)).toMatchObject({ position: "absolute", top: style(1).top });
    expect(style(4).start).toBe(style(2).start);
    expect(style(4).top).toBe(style(2).top! + 100 + CARD_GAP);
  });

  it("stays packed when something not yet measured joins the grid", async () => {
    const { mock } = await board();
    const snap = await mock.api.orchestrator.getSnapshot();
    const grid = () => screen.getByTestId("overview-grid");
    for (let i = 0; i < grid().children.length; i += 1) await act(async () => void fireEvent(grid().children[i] as never, "layout", { nativeEvent: { layout: { x: 0, y: 0, width: 300, height: 100 } } }));
    await act(async () => {
      for (const at of [0, 1]) mock.control.pushChange({ kind: "session-state", sessionId: snap.sessions[at]!.id, state: "idle" });
    });
    // The idle group's header is new, and nothing has measured it.
    expect(StyleSheet.flatten(screen.getByTestId("triage-group-idle").props.style)).toMatchObject({ position: "absolute" });
    expect(StyleSheet.flatten(grid().props.style)).not.toHaveProperty("flexWrap");
  });

  it("draws a card as the kit does: low surface, hairline border, medium corners (R-CARD-1)", async () => {
    await board();
    const theme = buildTheme("light");
    expect(StyleSheet.flatten(screen.getAllByTestId("overview-card")[0]!.props.style)).toMatchObject({ backgroundColor: theme.extraColors.surfaceContainerLow, borderColor: theme.colors.outlineVariant, borderWidth: 1, borderRadius: shape.medium });
  });

  // M2 review B1: the status bar's way to a waiting question went with it; this one stays.
  it.each(["all", "needs-you"] as const)("leads from a waiting question to its coordinator under %s", async (filter) => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("alpha", ["remote:github.com/acme-org/app"]);
    await board(mock);
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "question", value: { request_id: "q1", coordinator: id, asker_session: "w1", asker_unit: "u1", subject: "Which base?", body: "", options: [], created_at: 1, escalated: true, status: "pending" } } }));
    await act(async () => useSessionFilter.getState().pick(filter));
    await act(async () => void fireEvent.press(screen.getByTestId("overview-question")));
    expect(openCoordinator).toHaveBeenCalledWith(id);
  });

  it("shows an empty state with Add project and New session, counts 0, when there are no sessions", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.api.orchestrator.getSnapshot = async () => ({ ...snap, sessions: [] });
    const { addProject, newSession } = await board(mock);
    expect(screen.getByTestId("session-filters")).toHaveTextContent(/All 0.*Needs you 0.*Errors 0.*Working 0.*Idle 0/);
    expect(screen.getByText("No sessions yet.")).toBeTruthy();
    expect(screen.getByText("Start a session to follow it here.")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Add project" })));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "New session" })));
    expect(addProject).toHaveBeenCalled();
    expect(newSession).toHaveBeenCalled();
  });

  it("does not ask a viewer to add or start what they cannot (#3547)", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    let shown = { ...snap, sessions: [] as typeof snap.sessions };
    mock.api.orchestrator.getSnapshot = async () => shown;
    mock.control.setRole("viewer");
    await board(mock);
    expect(screen.getByText("Sessions show here once one is started.")).toBeTruthy();
    expect(screen.queryByText("Start a session to follow it here.")).toBeNull();
    await screen.unmount();
    shown = { ...shown, locations: [] };
    await board(mock);
    expect(screen.getByText("Worktrees and sessions show here once a project is added.")).toBeTruthy();
    expect(screen.queryByText(/^Add a project/)).toBeNull();
  });

  it("notes an offline daemon's sessions, left out of the counts", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.control.pushChange({ kind: "daemon-status", daemonId: snap.daemons[1]!.id, status: "offline" });
    await board(mock);
    expect(screen.getByTestId("session-filters")).toHaveTextContent(/Needs you 7/);
    expect(screen.getByTestId("triage-offline")).toHaveTextContent("30 sessions on offline daemons are not counted.");
  });

  // #1956 T017 (US3 scenarios 1-3; FR-007): the parallel-count badge on the card.
  describe("parallel-count badge", () => {
    it("shows the count on a card with two or more running sessions, none below", async () => {
      await board();
      // feature-2 (l2) holds two working and one waiting session; default (l1) one working, one waiting.
      expect(within(cardOf("project-11: feature-2")).getByTestId("card-runs").props.accessibilityLabel).toBe("Open runs, 3 running in parallel");
      expect(within(cardOf("project-11: feature-2")).getByText("3")).toBeTruthy();
      expect(within(cardOf("project-11: default worktree")).getByTestId("card-runs")).toBeTruthy();
      // feature-3 (l3) holds a stopped and a working session: one running.
      expect(within(cardOf("project-11: feature-3")).queryByTestId("card-runs")).toBeNull();
    });

    it("opens Runs and not Changes from the badge; the rest of the card still opens Changes", async () => {
      const { runs, changes } = await board();
      const card = cardOf("project-11: feature-2");
      await act(async () => fireEvent.press(within(card).getByTestId("card-runs")));
      expect(runs).toEqual(["d1-p1-l2"]);
      expect(changes).toHaveLength(0);
      await act(async () => fireEvent.press(within(card).getByTestId("overview-card-open")));
      expect(changes).toHaveLength(1);
      expect(runs).toHaveLength(1);
    });

    it("follows the snapshot: gone at one running session", async () => {
      const { mock } = await board();
      const snap = await mock.api.orchestrator.getSnapshot();
      await act(async () => mock.control.pushChange({ kind: "session-state", sessionId: snap.sessions[1]!.id, state: "idle" }));
      expect(within(cardOf("project-11: default worktree")).queryByTestId("card-runs")).toBeNull();
    });

    it("hides the count on a stale card when the connection drops", async () => {
      const { mock } = await board();
      await act(async () => mock.control.dropConnection());
      expect(screen.getAllByTestId("card-stale").length).toBeGreaterThan(0);
      expect(screen.queryAllByTestId("card-runs")).toHaveLength(0);
    });

    it("does not count an offline daemon's sessions", async () => {
      const mock = createMockApi();
      const snap = await mock.api.orchestrator.getSnapshot();
      mock.control.pushChange({ kind: "daemon-status", daemonId: snap.daemons[0]!.id, status: "offline" });
      await board(mock);
      expect(within(cardOf("project-11: feature-2")).queryByTestId("card-runs")).toBeNull();
    });
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await board();
    expect(screen.getByTestId("session-filters")).toHaveTextContent(/Czekają na ciebie 13/);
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

// 3069 FR-004: the bar's filters list one group; the choice is kept while a session is open.
describe("Overview filters", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    useSessionFilter.getState().pick("all");
  });
  const filter = (name: string) => act(async () => fireEvent.press(screen.getByTestId(`session-filter-${name}`)));

  it("lists the chosen group's sessions only, on their cards, and keeps the choice", async () => {
    await board();
    await filter("errors");
    expect(order().filter((x) => x.startsWith("triage-group-"))).toEqual(["triage-group-errors"]);
    expect(screen.getAllByTestId("overview-session")).toHaveLength(12);
    await screen.unmount();
    await board();
    expect(screen.getAllByTestId("overview-session")).toHaveLength(12);
    expect(screen.getByTestId("session-filter-errors").props.accessibilityState.selected).toBe(true);
  });

  it("says an empty filter is empty and stays chosen", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.api.orchestrator.getSnapshot = async () => ({ ...snap, sessions: snap.sessions.filter((s) => s.state !== "error") });
    await board(mock);
    await filter("errors");
    expect(screen.getByTestId("filter-empty")).toHaveTextContent(/Nothing here\..*Choose another filter to see more sessions\./);
    expect(screen.queryByTestId("overview-card")).toBeNull();
  });
});
