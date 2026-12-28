// Sections of the Settings page one after the other, each as its panel holds it, for component tests of what
// they hold (2174 T069, #3109 T005).
import React from "react";
import { act } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsData, SettingsSection, type SettingsSectionId } from "../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../src/features/platform/sidebar/SnapshotProvider";
import { renderWithApi } from "./renderWithApi";

// Account's Sign out routes; the sections need a router even where a test does not use it.
jest.mock("expo-router", () => require("./mockRouter").expoRouter);

/** Renders `sections` over `mock` and lets them load. */
export async function openSections(sections: readonly SettingsSectionId[], mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsData>
        {sections.map((id) => (
          <SettingsSection key={id} id={id} />
        ))}
      </SettingsData>
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

/** The daemon- and orchestrator-backed sections together: Projects, Integrations and Tokens. */
export const openSettings = (mock = createMockApi()) => openSections(["projects", "integrations", "tokens"], mock);
