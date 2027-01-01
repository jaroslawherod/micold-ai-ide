// #2381 M5.8: the board, All sessions, the Runs screen and the desk's waiting cards on the kit and theme A.
import React from "react";
import { AccessibilityInfo, StyleSheet } from "react-native";
import { act, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId, locationId, type TaskRow } from "@micold/protocol";
import { Desk } from "../../../src/features/coordination/desk/Desk";
import { RunsView } from "../../../src/features/coordination/runs/RunsView";
import { coordinatorTabKey } from "../../../src/features/coordination/useCoordinatorTab";
import { Overview } from "../../../src/features/platform/overview/Overview";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { colors, shape } from "../../../src/theme/tokens.generated";
import { loadPage } from "../../support/mockRouter";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1280, height: 900, scale: 1, fontScale: 1 }) }));
jest.setTimeout(20_000);

const c = colors.light;
const PROJECT = "remote:github.com/acme-org/app";
const CARD = { backgroundColor: c.surfaceContainerLow, borderColor: c.outlineVariant, borderWidth: 1, borderRadius: shape.medium };

type Node = { props: { style?: unknown }; children: (Node | string)[] };
const styleOf = (n: Node) => {
  const style = typeof n.props.style === "function" ? (n.props.style as (s: object) => unknown)({ pressed: false }) : n.props.style;
  return (StyleSheet.flatten(style as never) ?? {}) as Record<string, unknown>;
};
/** The styles of an element and everything inside it. */
const styles = (n: Node): Record<string, unknown>[] => [styleOf(n), ...n.children.flatMap((child) => (typeof child === "string" ? [] : styles(child)))];
const byId = (testID: string) => screen.getAllByTestId(testID)[0] as unknown as Node;
const isCard = (n: Node) => expect(styles(n)).toContainEqual(expect.objectContaining(CARD));

async function show(ui: React.ReactElement, mock = createMockApi()) {
  const { view } = renderWithApi(<SnapshotProvider>{ui}</SnapshotProvider>, mock);
  await view;
  await act(async () => {});
  return mock;
}

beforeEach(() => {
  localeStore.getState().setLocale("en");
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
});
afterEach(() => jest.restoreAllMocks());

describe("All sessions' look (#2381 M5.8)", () => {
  const overview = <Overview wide estimatedWidth={1000} onOpenSession={() => {}} />;

  it("draws a worktree as a card with rows of the kit's shape", async () => {
    await show(overview);
    isCard(byId("overview-card"));
    expect(styleOf(byId("overview-card")).backgroundColor).toBe(c.surfaceContainerLow);
    expect(styleOf(byId("overview-session")).borderRadius).toBe(shape.small);
    expect(styleOf(byId("overview-card-open")).borderRadius).toBe(shape.medium);
    // A card is a group, not a heading of the page's outline.
    expect(within(screen.getAllByTestId("overview-card")[0]!).queryByRole("header")).toBeNull();
  });

  it("draws a stale card unfaded, marked in words (#3090)", async () => {
    const mock = await show(overview);
    const snap = await mock.api.orchestrator.getSnapshot();
    await act(async () => {
      mock.control.pushChange({ kind: "daemon-status", daemonId: snap.daemons[0]!.id, status: "offline" });
    });
    const card = screen.getAllByTestId("overview-card").find((el) => within(el).queryByTestId("card-stale"))!;
    // A faded card drops its muted text below 4.5:1 (R-COLOR-3).
    expect(styles(card as unknown as Node).filter((s) => s.opacity !== undefined && s.opacity !== 1)).toEqual([]);
    expect(within(card).getByTestId("card-stale")).toHaveTextContent("Last known");
  });

  it("says that there is nothing to show as the kit's empty state", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getSnapshot = async () => ({ seq: 0, daemons: [{ id: daemonId("d1"), name: "one", status: "online" }], projects: [], locations: [], sessions: [] });
    await show(overview, mock);
    expect(screen.getByRole("header", { name: "No worktrees to show." })).toBeTruthy();
    expect(screen.getByRole("button", { name: "New session" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add project" })).toBeTruthy();
  });

  it("draws a run's row with the kit's shape", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const location = snap.locations.find((l) => l.id === locationId("d1-p1-l2"))!;
    const project = snap.projects.find((p) => p.id === location.projectId)!;
    await show(<RunsView project={project} location={location} onBack={() => {}} onOpenSession={() => {}} />, mock);
    expect(styleOf(byId("run-row")).borderRadius).toBe(shape.medium);
  });
});

const task = (coordinator: string, id: string): TaskRow =>
  ({ id, coordinator, project: PROJECT, title: id, phase: "todo", position: 0, phase_since: 0, holds_slot: false }) as TaskRow;

async function desk(tab: "kanban" | "children", fields: Partial<TaskRow> = {}) {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
  window.localStorage.setItem(coordinatorTabKey(id), tab);
  loadPage({ id }, "/coordinator");
  await show(<Desk />, mock);
  await act(async () => {
    mock.control.pushBatch([{ kind: "upsert", entity: { type: "task", value: { ...task(id, "a"), ...fields } } }]);
  });
}

describe("The board's look (#2381 M5.8)", () => {
  it("draws an item as a card with its actions in a menu", async () => {
    await desk("kanban");
    expect(styleOf(byId("task-a"))).toEqual(expect.objectContaining(CARD));
    expect(byId("task-menu-a")).toBeTruthy();
  });

  it("draws an item's times as muted as their labels (#3090)", async () => {
    await desk("kanban", { hold: { since: 0, by: { kind: "user", name: "Ann" } } as TaskRow["hold"] });
    for (const id of ["task-since-a", "task-hold-since-a"]) {
      expect(styles(byId(id))).toContainEqual(expect.objectContaining({ color: c.onSurfaceVariant }));
    }
  });
});
