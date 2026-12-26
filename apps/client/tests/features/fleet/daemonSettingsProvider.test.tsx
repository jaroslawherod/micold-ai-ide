// 2174 M3a Review A F1: the Settings page reads each online daemon's settings once, and again when a
// daemon leaves the list and comes back (offline, then online) or when its last read failed.
import React from "react";
import { act } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { DaemonId } from "@micold/protocol";
import { DaemonSettingsProvider, SWITCHES } from "../../../src/features/fleet/DaemonSettingsSection";
import { renderWithApi } from "../../support/renderWithApi";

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
  it("offers a daemon the worktree guard and terminal history only", () => {
    expect(SWITCHES.filter(([, , section]) => section === "daemons").map(([name]) => name)).toEqual(["worktreeGuard", "saveTerminalHistory"]);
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
