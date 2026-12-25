// 2383 T022 (FR-013, FR-014, US5 scenario 3): the banner shows above 85% and never at or below it;
// no snapshot shows nothing and no error.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { daemonId, type MemorySnapshot } from "@micold/protocol";
import { MemoryBanner } from "../../../src/features/fleet/MemoryBanner";
import { Sidebar } from "../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

const snapshot = (percent_used: number): MemorySnapshot => ({
  available_mib: 100,
  current_mib: 5000,
  events: { high: 0, max: 0, oom: 0, oom_kill: 0 },
  limit_mib: 6144,
  percent_used,
  reclaimable_mib: 0,
  taken_at: 1,
});

describe("MemoryBanner", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows at 86%, with the daemon and the figures", async () => {
    const { view } = renderWithApi(<MemoryBanner daemonName="box" memory={snapshot(86)} />);
    await view;
    expect(screen.getByTestId("memory-banner")).toHaveTextContent("Memory is nearly full on box: 86% of 6144 MiB in use.");
    expect(screen.getByRole("alert")).toBeTruthy();
  });

  it.each([85, 84, 0])("shows nothing at %i%%", async (percent) => {
    const { view } = renderWithApi(<MemoryBanner daemonName="box" memory={snapshot(percent)} />);
    await view;
    expect(screen.queryByTestId("memory-banner")).toBeNull();
  });

  it.each([null, undefined])("shows nothing and no error for %s", async (memory) => {
    const { view } = renderWithApi(<MemoryBanner daemonName="box" memory={memory} />);
    await view;
    expect(screen.queryByTestId("memory-banner")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("shows in the sidebar's daemon row from the daemon's reported memory", async () => {
    const { mock, view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
    );
    mock.control.setMemory(daemonId("d1"), snapshot(90));
    await view;
    await act(async () => {});
    expect(screen.getAllByTestId("memory-banner")).toHaveLength(1);
  });
});
