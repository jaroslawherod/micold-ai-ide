// The daemon- and orchestrator-backed sections of the Settings page (Projects, Daemons, Integrations, Tokens) one after the other,
// for component tests of what they hold (2174 T069: the settings dialog's parts moved there).
import React from "react";
import { act } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsSections } from "../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../src/features/platform/sidebar/SnapshotProvider";
import { renderWithApi } from "./renderWithApi";

// Account's Sign out routes; the sections need a router even where a test does not use it.
jest.mock("expo-router", () => require("./mockRouter").expoRouter);

/** Renders the Projects, Daemons, Integrations and Tokens sections over `mock` and lets them load. */
export async function openSettings(mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsSections sections={["projects", "daemons", "integrations", "tokens"]} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}
