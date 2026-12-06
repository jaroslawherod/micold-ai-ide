// The daemon-backed sections of the Settings page (Daemons, Integrations, Tokens) one after the other,
// for component tests of what they hold (2174 T069: the settings dialog's parts moved there).
import React from "react";
import { act } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsSections } from "../../src/features/settings/SettingsPage";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { renderWithApi } from "./renderWithApi";

// Account's Sign out routes; the sections need a router even where a test does not use it.
jest.mock("expo-router", () => require("./mockRouter").expoRouter);

/** Renders the Daemons, Integrations and Tokens sections over `mock` and lets them load. */
export async function openSettings(mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsSections sections={["daemons", "integrations", "tokens"]} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}
