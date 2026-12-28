// 2174 M3a Review A F1: the Settings page reads each online daemon's settings once, and again when a
// daemon leaves the list and comes back (offline, then online) or when its last read failed.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { ApiError, type DaemonId } from "@micold/protocol";
import { DaemonSettingsProvider, SWITCHES } from "../../../src/features/fleet/DaemonSettingsSection";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { expectFailed, expectLoading, holdFirst } from "../../support/reads";
import { openPanels } from "../../support/settings";

async function mount(mock: ReturnType<typeof createMockApi>, first: readonly DaemonId[]) {
  const ui = (daemons: readonly DaemonId[]) => (
    <DaemonSettingsProvider daemons={daemons}>{null}</DaemonSettingsProvider>
  );
  const { view, rerender } = renderWithApi(ui(first), mock);
  await view;
  await act(async () => {});
  return async (daemons: readonly DaemonId[]) => {
    await act(async () => rerender(ui(daemons)));
    await act(async () => {});
  };
}

describe("DaemonSettingsProvider", () => {
  it("offers a daemon's integration switches only (#3074)", () => {
    expect(SWITCHES.map(([name]) => name)).toEqual(["pullRequests", "githubIssues", "jira"]);
  });

  it("reads a daemon again when it goes offline and comes back", async () => {
    const mock = createMockApi();
    const [daemon] = (await mock.api.orchestrator.getSnapshot()).daemons.map((d) => d.id);
    const read = jest.spyOn(mock.api.orchestrator, "getSettings");
    const show = await mount(mock, [daemon!]);
    await show([daemon!]);
    expect(read).toHaveBeenCalledTimes(1);
    await show([]);
    await show([daemon!]);
    expect(read).toHaveBeenCalledTimes(2);
  });

  it("reads a daemon again after a failed read when the list changes", async () => {
    const mock = createMockApi();
    const [a, b] = (await mock.api.orchestrator.getSnapshot()).daemons.map((d) => d.id);
    const read = jest.spyOn(mock.api.orchestrator, "getSettings").mockRejectedValueOnce(new Error("offline"));
    const show = await mount(mock, [a!]);
    expect(read).toHaveBeenCalledTimes(1);
    await show([a!, b ?? a!]);
    expect(read.mock.calls.filter(([id]) => id === a)).toHaveLength(2);
  });
});

// #3109 (FR-006, FR-007).
describe("the daemon settings are Integrations' own", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("are asked by no other section, and once by Integrations however often it is opened", async () => {
    const mock = createMockApi();
    const read = jest.spyOn(mock.api.orchestrator, "getSettings");
    const online = (await mock.api.orchestrator.getSnapshot()).daemons.filter((d) => d.status === "online").length;
    const { show } = await openPanels("account", mock);
    for (const id of ["appearance", "projects", "coordinators", "tokens", "users"] as const) await show(id);
    expect(read).not.toHaveBeenCalled();
    await show("integrations");
    expect(read).toHaveBeenCalledTimes(online);
    await show("tokens");
    await show("integrations");
    expect(read).toHaveBeenCalledTimes(online);
  });

  it("are asked again after a failure when Integrations is opened again, not when it is left", async () => {
    const mock = createMockApi();
    const read = jest.spyOn(mock.api.orchestrator, "getSettings").mockRejectedValue(new ApiError("timeout"));
    const { show } = await openPanels("integrations", mock);
    const asked = read.mock.calls.length;
    expect(screen.queryByRole("switch", { name: "Jira" })).toBeNull();
    expect(screen.getAllByText(/^Integrations unavailable/).length).toBeGreaterThan(0);
    read.mockRestore();
    const again = jest.spyOn(mock.api.orchestrator, "getSettings");
    await show("account");
    expect(again).not.toHaveBeenCalled();
    await show("integrations");
    expect(again).toHaveBeenCalledTimes(asked);
    expect(screen.getAllByRole("switch", { name: "Jira" })).toHaveLength(asked);
    expect(screen.queryByText(/^Integrations unavailable/)).toBeNull();
  });
});

// #3109 (FR-008).
it("shows an indicator per daemon while its settings are read, then the reason or the switches", async () => {
  localeStore.getState().setLocale("en");
  const mock = createMockApi();
  const online = (await mock.api.orchestrator.getSnapshot()).daemons.filter((d) => d.status === "online");
  const [held, ...others] = online.map((d) => `settings-daemon-${d.id}`);
  const read = holdFirst(mock, "getSettings");
  const { show } = await openPanels("integrations", mock);
  expectLoading(held!, "Integrations");
  for (const other of others) expect(screen.queryByTestId(`${other}-loading`)).toBeNull();
  await read.fail();
  expectFailed(held!, "Integrations");
  await show("account");
  await show("integrations");
  expect(screen.queryByTestId(/^settings-daemon-.*-(loading|failed)$/)).toBeNull();
  expect(screen.getAllByRole("switch", { name: "Jira" })).toHaveLength(online.length);
});
