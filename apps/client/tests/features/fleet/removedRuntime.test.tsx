// #2492 US5 scenario 1: a daemon entry of a removed runtime stays listed, and its line says that the
// runtime is no longer supported. A kubernetes daemon's line does not.
import React from "react";
import { act, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsSections } from "../../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.setTimeout(20_000);

async function rowOf(kind: string) {
  const mock = createMockApi();
  const details = mock.api.orchestrator.listDaemonDetails.bind(mock.api.orchestrator);
  mock.api.orchestrator.listDaemonDetails = async () => (await details()).map((d) => (d.id === "d1" ? { ...d, kind } : d));
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsSections sections={["daemons"]} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return within(screen.getByTestId("daemon-row-d1"));
}

describe("a daemon entry of a removed runtime", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it.each(["host", "ssh", "container"])("of kind %s is shown as no longer supported", async (kind) => {
    const row = await rowOf(kind);
    expect(row.getByText(new RegExp(`^${kind}: runtime no longer supported · protocol`))).toBeTruthy();
  });

  it("is not what a kubernetes daemon is shown as", async () => {
    const row = await rowOf("kubernetes");
    expect(row.getByText(/^kubernetes · protocol/)).toBeTruthy();
    expect(row.queryByText(/no longer supported/)).toBeNull();
  });
});
