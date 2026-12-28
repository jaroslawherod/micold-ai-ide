// #2061 M6c2 (T257), 3069 FR-207: the Claude plan usage of each online daemon in All sessions' sidebar
// status: every window and its reset, a warning at the daemon's threshold, a refresh every minute, and
// nothing while the daemon holds no usage; in both languages.
import React from "react";
import { Platform } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import type { PlanUsage } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import Index from "../../../../app/(app)/sessions";
import { localeStore } from "../../../../src/i18n/localeStore";
import { PLAN_USAGE_REFRESH_MS } from "../../../../src/features/platform/navigation/PlanUsageStatus";
import { colors } from "../../../../src/theme/tokens.generated";
import { loadPage } from "../../../support/mockRouter";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
beforeEach(() => loadPage());

const SOON = Math.floor(Date.now() / 1000) + 3600;
const usage = (weekly: number): PlanUsage => ({
  windows: [
    { key: "five_hour", name: "5-hour", usedTenths: 420, resetsAt: SOON },
    { key: "seven_day", name: "Weekly", usedTenths: weekly },
  ],
  headline: 1,
  warnPercent: 80,
  obtainedAt: 1,
});

/** A mock whose first online daemon holds `held`, All sessions rendered over it. */
async function openWith(held: PlanUsage | null) {
  localeStore.getState().setLocale("en");
  const mock = createMockApi();
  const snap = await mock.api.orchestrator.getSnapshot();
  const only = snap.daemons.filter((d) => d.status === "online")[0]!;
  mock.control.setPlanUsage(only.id, held);
  const { view } = renderWithApi(<Index />, mock);
  await view;
  await act(async () => {});
  return { mock, id: only.id };
}
const closed = () => screen.queryByTestId("desk-status-plan");
const openPanel = () => act(async () => void fireEvent.press(screen.getByTestId("desk-status-line")));

it("shows nothing while the daemon holds no usage", async () => {
  const { id } = await openWith(null);
  expect(closed()).toBeNull();
  await openPanel();
  expect(screen.queryByTestId(`desk-status-plan-${id}`)).toBeNull();
});

it("shows the highest percent in the sidebar, and every window with its reset in the panel", async () => {
  // Frozen at local noon (only Date is faked), so the reset an hour on is the same day at any real time of day.
  const noon = new Date(2026, 5, 15, 12, 0, 0);
  jest.useFakeTimers({ now: noon, doNotFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "setImmediate", "clearImmediate", "nextTick", "queueMicrotask", "requestAnimationFrame", "cancelAnimationFrame", "requestIdleCallback", "cancelIdleCallback", "hrtime", "performance"] });
  try {
    const held = usage(500);
    held.windows[0] = { ...held.windows[0]!, resetsAt: noon.getTime() / 1000 + 3600 };
    const { id } = await openWith(held);
    expect(closed()).toHaveTextContent("Plan 50%");
    await openPanel();
    const entry = within(screen.getByTestId(`desk-status-plan-${id}`));
    expect(entry.getByText(/^Plan 5-hour: 42% · resets 01:00\sPM$/)).toBeTruthy();
    expect(entry.getByText("Plan weekly: 50%")).toBeTruthy();
    expect(entry.queryByText(/near the limit/)).toBeNull();
  } finally {
    jest.useRealTimers();
  }
});

it("leaves out a window past its reset, and names the daemons in a tooltip", async () => {
  const held = usage(500);
  held.windows[0] = { ...held.windows[0]!, resetsAt: Math.floor(Date.now() / 1000) - 60 };
  const web = Platform.OS;
  Platform.OS = "web";
  try {
    const { id } = await openWith(held);
    await openPanel();
    const entry = screen.getByTestId(`desk-status-plan-${id}`);
    expect(within(entry).queryByText(/5-hour/)).toBeNull();
    expect(entry.parent).toHaveProp("title", expect.any(String));
  } finally {
    Platform.OS = web;
  }
});

it("warns at the daemon's threshold, in words and not only in colour", async () => {
  await openWith(usage(835));
  expect(closed()).toHaveTextContent("Plan 84% · near the limit");
  expect(closed()).toHaveStyle({ color: colors.light.error });
});

it("speaks Polish", async () => {
  const { id } = await openWith(usage(835));
  await act(async () => localeStore.getState().setLocale("pl"));
  await openPanel();
  expect(within(screen.getByTestId(`desk-status-plan-${id}`)).getByText("Plan tygodniowy: 84% · blisko limitu")).toBeTruthy();
  await act(async () => localeStore.getState().setLocale("en"));
});

it("asks again every minute and drops the percent once the daemon holds none", async () => {
  jest.useFakeTimers();
  try {
    const { mock, id } = await openWith(usage(500));
    expect(closed()).toHaveTextContent("Plan 50%");
    mock.control.setPlanUsage(id, usage(610));
    await act(async () => {
      jest.advanceTimersByTime(PLAN_USAGE_REFRESH_MS);
    });
    expect(closed()).toHaveTextContent("Plan 61%");
    mock.control.setPlanUsage(id, null);
    await act(async () => {
      jest.advanceTimersByTime(PLAN_USAGE_REFRESH_MS);
    });
    expect(closed()).toBeNull();
  } finally {
    jest.useRealTimers();
  }
});
