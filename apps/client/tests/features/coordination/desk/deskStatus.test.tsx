// #3030 US2 (FR-007 to FR-010), 3069 US2: the status line at the foot of the coordinator list and its mark on the rail, in every
// situation of specs/3030-desk-bottom/data-model.md, and the plan readings behind it.
import React from "react";
import { Text } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { daemonId, type Daemon, type DaemonId, type PlanUsage } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { PLAN_USAGE_REFRESH_MS, usePlanUsages } from "../../../../src/features/platform/navigation/PlanUsageStatus";
import { localeStore } from "../../../../src/i18n/localeStore";
import { preferences } from "../../../../src/platform/preferences";
import { renderWithApi } from "../../../support/renderWithApi";
import { openDesk, press, push, type Mock } from "./support";
import { closedPercent, planEntries } from "../../../../src/features/coordination/desk/DeskStatus";
import type { PlanReading } from "../../../../src/features/platform/navigation/PlanUsageStatus";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
const mockWindow = { width: 1440, height: 900, scale: 1, fontScale: 1 };
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => mockWindow }));

const D1 = daemonId("d1");
const D2 = daemonId("d2");

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  preferences.setState({ drawerCollapsed: false });
  mockWindow.width = 1440;
  mockWindow.height = 900;
});

const plan = (usedTenths: number, over: Partial<PlanUsage> = {}): PlanUsage => ({
  windows: [
    { key: "five_hour", name: "5-hour", usedTenths },
    { key: "seven_day", name: "Weekly", usedTenths: 100 },
  ],
  headline: 0,
  warnPercent: 80,
  obtainedAt: 1,
  ...over,
});
const daemon = (id: DaemonId, status: Daemon["status"], name = id === "d1" ? "workstation" : "build-box") => ({ type: "daemon" as const, value: { id, name, status } });

async function open(...held: [DaemonId, PlanUsage | null][]): Promise<Mock> {
  const mock = createMockApi();
  for (const [id, usage] of held) mock.control.setPlanUsage(id, usage);
  await openDesk(mock, {});
  return mock;
}
const has = (id: string) => screen.queryByTestId(id) !== null;
const line = () => screen.getByTestId("desk-status-line");
const openPanel = () => press("desk-status-line");

const reading = (...windows: [percent: number, warning?: boolean][]): PlanReading => {
  const each = windows.map(([percent, warning = false]) => ({ percent, warning, line: `${percent}${warning ? "!" : ""}` }));
  return { headline: { window: "w", percent: each[0]!.percent, after: [], line: "" }, all: each.map((w) => w.line).join("; "), warning: each.some((w) => w.warning), windows: each };
};
const named = (...ids: string[]) => ids.map((id) => ({ id: daemonId(id), name: id }));

describe("the plan readings (3069 FR-014, FR-015)", () => {
  it("shares one entry between daemons whose readings are written the same, and leaves out one without a reading", () => {
    const readings = new Map([[D1, reading([9])], [D2, reading([9])], [daemonId("d3"), reading([9, true])]]);
    expect(planEntries(named("d1", "d2", "d3", "d4"), readings).map((e) => e.names)).toEqual([["d1", "d2"], ["d3"]]);
  });

  it("closes on the highest window at or over its warning level, else the highest of all", () => {
    const entries = (...r: PlanReading[]) => planEntries(named(...r.map((_, i) => `d${i}`)), new Map(r.map((x, i) => [daemonId(`d${i}`), x])));
    expect(closedPercent(entries(reading([42], [10]), reading([70])))).toEqual({ percent: 70, warning: false });
    expect(closedPercent(entries(reading([50, true]), reading([90])))).toEqual({ percent: 50, warning: true });
    expect(closedPercent([])).toBeNull();
  });
});

describe("the status under the list", () => {
  it("is one line with the connection, the daemons and the plan, after All sessions, and the desk has no strip", async () => {
    const mock = await open([D1, plan(420)]);
    await push(mock, daemon(D2, "offline"));
    expect(screen.getByTestId("desk-status").props).toMatchObject({ role: "group", accessibilityLabel: "Status" });
    expect(screen.getByTestId("desk-status-connection")).toHaveTextContent("Connected");
    expect(screen.getByTestId("desk-status-daemons")).toHaveTextContent("1 of 2");
    expect(screen.getByTestId("desk-status-plan")).toHaveTextContent("Plan 42%");
    expect(line().props).toMatchObject({ accessibilityRole: "button", accessibilityLabel: "Status: Connected · 1 of 2 · Plan 42%" });
    const order = screen.getAllByTestId(/^(all-sessions-entry|desk-status)$/).map((n) => n.props.testID);
    expect(order).toEqual(["all-sessions-entry", "desk-status"]);
    expect(has("status-bar")).toBe(false);
    expect(has("desk-status-panel")).toBe(false);
  });

  it("opens a panel on a press, with every window of one daemon's plan", async () => {
    await open([D1, plan(420)], [D2, null]);
    await openPanel();
    expect(screen.getByTestId("desk-status-popover").props).toMatchObject({ role: "dialog", accessibilityLabel: "Status" });
    expect(screen.getByTestId("desk-status-panel-connection")).toHaveTextContent("Connected");
    expect(screen.getByTestId("desk-status-panel-daemons")).toHaveTextContent("2 of 2 daemons online");
    const entry = within(screen.getByTestId("desk-status-plan-d1"));
    expect(entry.getByText("Plan, workstation")).toBeTruthy();
    expect(entry.getByText("Plan 5-hour: 42%")).toBeTruthy();
    expect(entry.getByText("Plan weekly: 10%")).toBeTruthy();
    expect(has("desk-status-plan-d2")).toBe(false);
    expect(line().props.accessibilityState).toEqual({ expanded: true });
  });

  it("shows a shared plan once, saying how many daemons and which, and two entries for two readings", async () => {
    const mock = await open([D1, plan(420)], [D2, plan(420)]);
    await openPanel();
    expect(screen.getByTestId("desk-status-plan-d1").props.accessibilityLabel).toBe("Plan, shared by 2 daemons: workstation, build-box");
    expect(has("desk-status-plan-d2")).toBe(false);
    await act(async () => mock.control.setPlanUsage(D2, plan(850)));
    await push(mock, daemon(D2, "offline"));
    await push(mock, daemon(D2, "online"));
    expect(screen.getByTestId("desk-status-plan-d2")).toHaveTextContent(/85% · near the limit/);
    expect(screen.getByTestId("desk-status-plan")).toHaveTextContent("Plan 85% · near the limit");
  });

  it.each([[799, false], [800, true]])("at %i tenths of a percent, with the level at 80 %, the warning is %s", async (usedTenths, warns) => {
    await open([D1, plan(usedTenths)]);
    expect(screen.queryByText(/near the limit/) !== null).toBe(warns);
  });

  it("says a plan's reset, and leaves out a window past it", async () => {
    const at = Math.floor(Date.now() / 1000);
    await open([D1, plan(420, { windows: [{ key: "five_hour", name: "5-hour", usedTenths: 900, resetsAt: at - 60 }, { key: "seven_day", name: "Weekly", usedTenths: 100, resetsAt: at + 3600 }], headline: 1 })], [D2, null]);
    expect(screen.getByTestId("desk-status-plan")).toHaveTextContent("Plan 10%");
    await openPanel();
    expect(screen.getByTestId("desk-status-plan-d1")).toHaveTextContent(/Plan weekly: 10% · resets .+/);
    expect(screen.queryByText(/90%/)).toBeNull();
  });

  it("before the first data says only that it is connected, and with no daemon 0 of 0", async () => {
    const mock = createMockApi();
    const snapshot = await mock.api.orchestrator.getSnapshot();
    let give: (s: typeof snapshot) => void = () => undefined;
    jest.spyOn(mock.api.orchestrator, "getSnapshot").mockReturnValue(new Promise((resolve) => (give = resolve)));
    await openDesk(mock, {});
    expect(screen.getByTestId("desk-status-connection")).toHaveTextContent("Connected");
    expect(has("desk-status-daemons")).toBe(false);
    await act(async () => give({ ...snapshot, daemons: [] }));
    expect(screen.getByTestId("desk-status-daemons")).toHaveTextContent("0 of 0");
    expect(has("desk-status-plan")).toBe(false);
  });

  it("not connected it says only that; the rest comes back with the connection", async () => {
    const mock = await open([D1, plan(420)]);
    await act(async () => mock.control.dropConnection());
    expect(screen.getByTestId("desk-status-connection")).toHaveTextContent("Not connected");
    expect(has("desk-status-daemons")).toBe(false);
    expect(has("desk-status-plan")).toBe(false);
    await openPanel();
    expect(screen.getByTestId("desk-status-panel")).toHaveTextContent("Not connected");
    expect(has("desk-status-plan-d1")).toBe(false);
    await act(async () => mock.control.restoreConnection());
    await act(async () => {});
    expect(screen.getByTestId("desk-status-daemons")).toHaveTextContent("2 of 2");
    expect(has("desk-status-plan-d1")).toBe(true);
  });

  it("shows a viewer the same", async () => {
    const mock = await open([D1, plan(420)]);
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.getByTestId("desk-status-daemons")).toHaveTextContent("2 of 2");
    expect(has("desk-status-plan")).toBe(true);
  });

  it("says it in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open([D1, plan(850)], [D2, plan(850)]);
    expect(screen.getByTestId("desk-status-daemons")).toHaveTextContent("2 z 2");
    expect(screen.getByTestId("desk-status-plan")).toHaveTextContent("Plan 85% · blisko limitu");
    await openPanel();
    expect(screen.getByTestId("desk-status-panel-daemons")).toHaveTextContent("Online: 2 z 2 demonów");
    expect(screen.getByTestId("desk-status-plan-d1")).toHaveTextContent(/^Plan wspólny dla 2 demonów/);
  });
});

describe("the mark on the rail", () => {
  const mark = () => screen.getByTestId("desk-status-mark");
  const glyph = () => within(mark()).getByText(/./, { includeHiddenElements: true }).props.children;

  it("says the whole status in words, on a press too, in each of its three states", async () => {
    preferences.setState({ drawerCollapsed: true });
    const mock = await open([D1, plan(420)]);
    expect(has("desk-status")).toBe(false);
    expect(mark().props.accessibilityLabel).toBe("Status: Connected · 2 of 2 daemons\nworkstation: Plan 5-hour: 42%; Plan weekly: 10%");
    await act(async () => fireEvent.press(mark()));
    expect(screen.getByTestId("desk-status-panel-daemons")).toHaveTextContent("2 of 2 daemons online");
    expect(screen.getByTestId("desk-status-plan-d1")).toBeTruthy();
    const glyphs = [glyph()];
    await act(async () => mock.control.setPlanUsage(D1, plan(900)));
    await act(async () => mock.control.dropConnection());
    expect(mark().props.accessibilityLabel).toBe("Status: Not connected");
    glyphs.push(glyph());
    await act(async () => mock.control.restoreConnection());
    await act(async () => {});
    expect(mark().props.accessibilityLabel).toMatch(/near the limit/);
    glyphs.push(glyph());
    expect(new Set(glyphs).size).toBe(3);
  });
});

describe("usePlanUsages", () => {
  function Probe({ ids }: { ids: DaemonId[] }) {
    const held = usePlanUsages(ids);
    return <Text testID="held">{[...held].map(([id, u]) => `${id}:${u.windows[0]!.usedTenths}`).join(" ")}</Text>;
  }
  const text = () => screen.getByTestId("held");

  async function setup(ids: DaemonId[]) {
    const mock = createMockApi();
    const asked: string[] = [];
    const answers: { id: string; give(u: PlanUsage | null): void; fail(): void }[] = [];
    mock.api.orchestrator.getPlanUsage = (id) => {
      asked.push(id);
      return new Promise((resolve, reject) => answers.push({ id, give: resolve, fail: () => reject(new Error("no")) }));
    };
    const { view, rerender } = renderWithApi(<Probe ids={ids} />, mock);
    await view;
    const answer = (at: number, u: PlanUsage | null) => act(async () => answers[at]!.give(u));
    return { asked, answers, answer, to: (next: DaemonId[]) => act(async () => void (await rerender(<Probe ids={next} />))) };
  }

  beforeEach(() => jest.useFakeTimers());
  afterEach(() => jest.useRealTimers());

  it("keeps the others' readings and minutes when one goes, and ignores its late reply", async () => {
    const { asked, answer, to } = await setup([D1, D2]);
    expect(asked).toEqual(["d1", "d2"]);
    await answer(0, plan(100));
    await to([D1]);
    expect(asked).toEqual(["d1", "d2"]);
    await answer(1, plan(200));
    expect(text()).toHaveTextContent("d1:100");
    await act(async () => jest.advanceTimersByTime(PLAN_USAGE_REFRESH_MS));
    expect(asked).toEqual(["d1", "d2", "d1"]);
  });

  it("reads one that comes at once, alone", async () => {
    const { asked, answer, to } = await setup([D1]);
    await answer(0, plan(100));
    await act(async () => jest.advanceTimersByTime(PLAN_USAGE_REFRESH_MS / 2));
    await to([D1, D2]);
    expect(asked).toEqual(["d1", "d2"]);
    await answer(1, plan(200));
    expect(text()).toHaveTextContent("d1:100 d2:200");
  });

  it("drops a reading that fails or is gone, and only that one", async () => {
    const { answers, answer } = await setup([D1, D2]);
    await answer(0, plan(100));
    await answer(1, plan(200));
    await act(async () => jest.advanceTimersByTime(PLAN_USAGE_REFRESH_MS));
    await act(async () => answers[2]!.fail());
    expect(text()).toHaveTextContent("d2:200");
    await answer(3, null);
    expect(text()).toHaveTextContent(/^$/);
  });

  it("an empty list clears all, and asks nothing more", async () => {
    const { asked, answer, to } = await setup([D1]);
    await answer(0, plan(100));
    await to([]);
    expect(text()).toHaveTextContent(/^$/);
    await act(async () => jest.advanceTimersByTime(3 * PLAN_USAGE_REFRESH_MS));
    expect(asked).toEqual(["d1"]);
  });
});
