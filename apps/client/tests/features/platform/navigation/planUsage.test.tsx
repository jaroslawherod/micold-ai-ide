// #2061 M6c2 (T257): the Claude plan usage of each online daemon in the status bar: the headline
// window and its reset, a warning look at the daemon's threshold, a refresh every minute, and
// nothing while the daemon holds no usage; in both languages.
import React from "react";
import { Platform } from "react-native";
import { act, screen } from "@testing-library/react-native";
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

/** A mock whose first online daemon holds `held`, the home screen rendered over it. */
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

it("shows nothing while the daemon holds no usage", async () => {
  const { id } = await openWith(null);
  expect(screen.queryByTestId(`status-bar-plan-${id}`)).toBeNull();
});

it("shows the headline window with its percent, and every window to a screen reader", async () => {
  // Frozen at local noon (only Date is faked), so the reset an hour on is the same day at any real time of day.
  const noon = new Date(2026, 5, 15, 12, 0, 0);
  jest.useFakeTimers({ now: noon, doNotFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "setImmediate", "clearImmediate", "nextTick", "queueMicrotask", "requestAnimationFrame", "cancelAnimationFrame", "requestIdleCallback", "cancelIdleCallback", "hrtime", "performance"] });
  try {
    const held = usage(500);
    held.windows[0] = { ...held.windows[0]!, resetsAt: noon.getTime() / 1000 + 3600 };
    const { id } = await openWith({ ...held, headline: 0 });
    const label = screen.getByTestId(`status-bar-plan-${id}`);
    expect(label).toHaveTextContent(/: Plan 5-hour: 42% · resets 01:00\sPM$/);
    expect(label).not.toHaveTextContent("near the limit");
    expect(label).toHaveProp("accessibilityLabel", expect.stringMatching(/Claude plan usage: .*Plan 5-hour: 42%.*; Plan weekly: 50%/));
  } finally {
    jest.useRealTimers();
  }
});

it("leaves out a window past its reset and lists the rest in a tooltip", async () => {
  const past = Math.floor(Date.now() / 1000) - 60;
  const held = usage(500);
  held.windows[0] = { ...held.windows[0]!, resetsAt: past };
  const { id } = await openWith({ ...held, headline: 1 });
  const label = screen.getByTestId(`status-bar-plan-${id}`);
  expect(label).toHaveProp("accessibilityLabel", expect.not.stringContaining("5-hour"));
  expect(label.parent).not.toHaveProp("title");
  const web = Platform.OS;
  Platform.OS = "web";
  try {
    const again = await openWith({ ...held, headline: 1 });
    expect(screen.getByTestId(`status-bar-plan-${again.id}`).parent).toHaveProp("title", expect.stringMatching(/Claude plan usage: .*Plan weekly: 50%/));
  } finally {
    Platform.OS = web;
  }
});

it("warns at the daemon's threshold, in words and not only in colour", async () => {
  const { id } = await openWith(usage(835));
  const label = screen.getByTestId(`status-bar-plan-${id}`);
  expect(label).toHaveTextContent(/: Plan weekly: 84% · near the limit$/);
  expect(screen.getByText(/near the limit$/)).toHaveStyle({ color: colors.light.error });
});

it("speaks Polish", async () => {
  const { id } = await openWith(usage(835));
  await act(async () => localeStore.getState().setLocale("pl"));
  expect(screen.getByTestId(`status-bar-plan-${id}`)).toHaveTextContent(/: Plan tygodniowy: 84% · blisko limitu$/);
  await act(async () => localeStore.getState().setLocale("en"));
});

it("asks again every minute and drops the label once the daemon holds none", async () => {
  jest.useFakeTimers();
  try {
    const { mock, id } = await openWith(usage(500));
    expect(screen.getByTestId(`status-bar-plan-${id}`)).toHaveTextContent(/: Plan weekly: 50%$/);
    mock.control.setPlanUsage(id, usage(610));
    await act(async () => {
      jest.advanceTimersByTime(PLAN_USAGE_REFRESH_MS);
    });
    expect(screen.getByTestId(`status-bar-plan-${id}`)).toHaveTextContent(/: Plan weekly: 61%$/);
    mock.control.setPlanUsage(id, null);
    await act(async () => {
      jest.advanceTimersByTime(PLAN_USAGE_REFRESH_MS);
    });
    expect(screen.queryByTestId(`status-bar-plan-${id}`)).toBeNull();
  } finally {
    jest.useRealTimers();
  }
});
