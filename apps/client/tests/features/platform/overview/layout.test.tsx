// The Overview grid and the stacking breakpoint (FR-012, SC-003, US3 scenarios 1-3; Edge Cases, Viewport).
import React from "react";
import { AccessibilityInfo, Animated, ScrollView, StyleSheet, Text, TextInput, View } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import Index from "../../../../app/(app)/sessions";
import { localeStore } from "../../../../src/i18n/localeStore";
import { CARD_GAP, CARD_MIN_WIDTH, gridColumns } from "../../../../src/theme/layout";
import { renderWithApi } from "../../../support/renderWithApi";
import { daemonId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;

// React Native loads these on first use, which is the first render: on a cold transform cache that
// took over a second of the first test's 5 s (#3467). Reading them here loads them outside it.
void [Animated.View, ScrollView, Text, TextInput, View];

/** The mock cut to its first project: enough cards for several columns. Rendering all 30 worktrees
 * took most of Jest's 5 s on a busy machine (#3467); Overview.test covers that many. */
function oneProject() {
  const mock = createMockApi();
  const all = mock.api.orchestrator.getSnapshot;
  mock.api.orchestrator.getSnapshot = async () => {
    const snap = await all();
    const locations = snap.locations.filter((l) => l.projectId === snap.projects[0]!.id);
    const ids = new Set(locations.map((l) => l.id));
    return { ...snap, projects: snap.projects.slice(0, 1), locations, sessions: snap.sessions.filter((s) => ids.has(s.locationId)) };
  };
  return mock;
}

async function at(width: number) {
  dims.mockReturnValue({ width, height: 900, scale: 1, fontScale: 1 });
  const { mock, view, rerender } = renderWithApi(<Index />, oneProject());
  await view;
  await act(async () => {});
  return { mock, rerender };
}
const cardWidths = () => screen.getAllByTestId("overview-card").map((c) => StyleSheet.flatten(c.props.style).width as number);

describe("gridColumns", () => {
  it("follows the grid rule: floor((w + gap) / (min + gap)), 1 to 5, one column when narrow", () => {
    expect([CARD_MIN_WIDTH, CARD_GAP]).toEqual([280, 16]);
    expect(gridColumns(279, true)).toBe(1);
    expect(gridColumns(576, true)).toBe(2);
    expect(gridColumns(575, true)).toBe(1);
    expect(gridColumns(5000, true)).toBe(5);
    expect(gridColumns(5000, false)).toBe(1);
  });
});

describe("home layout", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
  });
  afterEach(() => jest.restoreAllMocks());

  it("puts the drawer beside a multi-column grid at 1280 px", async () => {
    await at(1280);
    expect(screen.getByTestId("drawer")).toBeTruthy();
    expect(screen.getAllByTestId("overview-card")).toHaveLength(5);
    const widths = cardWidths();
    expect(new Set(widths).size).toBe(1);
    expect(widths[0]).toBeGreaterThanOrEqual(CARD_MIN_WIDTH);
    expect(widths[0]! * 3).toBeLessThan(1280 - 300);
  });

  it("uses the wide arrangement at exactly 600 px, and at 599 px the list level alone (2174 FR-005)", async () => {
    await at(600);
    expect(screen.getByTestId("drawer")).toBeTruthy();
    await screen.unmount();
    await at(599);
    expect(screen.queryByTestId("drawer")).toBeNull();
    expect(screen.queryByTestId("sidebar-pane")).toBeNull();
    expect(screen.getByTestId("overview-pane")).toBeTruthy();
  });

  it.each([599, 390, 319, 160])("keeps every card inside a %i px window with no horizontal scroll", async (width) => {
    await at(width);
    for (const w of cardWidths()) expect(w).toBeLessThanOrEqual(width);
    expect(screen.queryByTestId("home-scroll")?.props.horizontal).toBeFalsy();
  });

  it("re-flows on resize and on the grid's measured width", async () => {
    const { rerender } = await at(1280);
    await fireEvent(screen.getByTestId("overview-grid"), "layout", { nativeEvent: { layout: { width: 592, height: 10, x: 0, y: 0 } } });
    expect(cardWidths()[0]).toBe((592 - CARD_GAP) / 2);
    dims.mockReturnValue({ width: 500, height: 900, scale: 1, fontScale: 1 });
    await rerender(<Index />);
    expect(screen.queryByTestId("drawer")).toBeNull();
  });

  it("floors a fractional card width so the last card of a row never wraps", async () => {
    await at(1280);
    await fireEvent(screen.getByTestId("overview-grid"), "layout", { nativeEvent: { layout: { width: 1000, height: 10, x: 0, y: 0 } } });
    const [w] = cardWidths();
    expect(Number.isInteger(w)).toBe(true);
    expect(w! * 3 + CARD_GAP * 2).toBeLessThanOrEqual(1000);
    expect(w).toBe(Math.floor((1000 - CARD_GAP * 2) / 3));
  });

  it("keeps a card in place when its state changes", async () => {
    const { mock } = await at(1280);
    const order = screen.getAllByTestId("overview-card").map((c) => c.props.accessibilityLabel);
    const snap = await mock.api.orchestrator.getSnapshot();
    await act(async () => mock.control.pushChange({ kind: "session-state", sessionId: snap.sessions[2]!.id, state: "error" }));
    expect(screen.getAllByTestId("overview-card").map((c) => c.props.accessibilityLabel)).toEqual(order);
  });

  // #1956 T018 (FR-007): the badge takes no room in the card's flow, so a card's height and its
  // session lines' height of 32 are the same with and without it.
  it("keeps card and line geometry with the parallel-count badge", async () => {
    await at(1280);
    const cards = screen.getAllByTestId("overview-card");
    const withBadge = cards.filter((c) => within(c).queryByTestId("card-runs"));
    const without = cards.filter((c) => !within(c).queryByTestId("card-runs"));
    expect(withBadge.length).toBeGreaterThan(0);
    expect(without.length).toBeGreaterThan(0);
    const style = (el: { props: { style?: unknown } }) => StyleSheet.flatten(el.props.style as never) as Record<string, unknown>;
    // The badge sits out of the flow, in the header corner.
    for (const card of withBadge) {
      const corner = within(card).getByTestId("card-runs-corner");
      expect(style(corner)).toMatchObject({ position: "absolute", top: expect.any(Number) });
    }
    // The card's own box and its lines are styled alike either way: no height grows with the badge.
    const box = ({ width, borderRadius, padding, height, minHeight }: Record<string, unknown>) => ({ width, borderRadius, padding, height, minHeight });
    expect(box(style(withBadge[0]!))).toEqual(box(style(without[0]!)));
    const lineHeights = (c: (typeof cards)[number]) =>
      within(c)
        .getAllByTestId("overview-session")
        .map((l) => StyleSheet.flatten((typeof l.props.style === "function" ? l.props.style({ pressed: false }) : l.props.style) as never) as { height?: number })
        .map((s) => s.height);
    for (const c of [withBadge[0]!, without[0]!]) for (const h of lineHeights(c)) expect(h).toBe(32);
  });

  it("shows an empty Overview with a message", async () => {
    dims.mockReturnValue({ width: 1280, height: 900, scale: 1, fontScale: 1 });
    const mock = createMockApi();
    mock.api.orchestrator.getSnapshot = async () => ({ seq: 0, daemons: [{ id: daemonId("d1"), name: "d1", status: "online" }], projects: [], locations: [], sessions: [] });
    const { view } = renderWithApi(<Index />, mock);
    await view;
    await act(async () => {});
    expect(screen.getByText("No worktrees to show.")).toBeTruthy();
  });
});
