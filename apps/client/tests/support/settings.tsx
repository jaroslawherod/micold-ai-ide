// Sections of the Settings page one after the other, each as its panel holds it, for component tests of what
// they hold (2174 T069, #3109 T005).
import React from "react";
import { act } from "@testing-library/react-native";
import { AppTabPanel } from "../../src/ui";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsSection, type SettingsSectionId } from "../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../src/features/platform/sidebar/SnapshotProvider";
import { OrchestratorTokensProvider } from "../../src/features/trackers/OrchestratorGithubTokens";
import { renderWithApi } from "./renderWithApi";

// Account's Sign out routes; the sections need a router even where a test does not use it.
jest.mock("expo-router", () => require("./mockRouter").expoRouter);

/** Renders `sections` over `mock` and lets them load. */
export async function openSections(sections: readonly SettingsSectionId[], mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <OrchestratorTokensProvider>
        {sections.map((id) => (
          <SettingsSection key={id} id={id} />
        ))}
      </OrchestratorTokensProvider>
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

/** The daemon- and orchestrator-backed sections together: Projects, Integrations and Tokens. */
export const openSettings = (mock = createMockApi()) => openSections(["projects", "integrations", "tokens"], mock);

/**
 * `sections` as the page holds them, each built when it is first shown and then kept: `show` picks the one on
 * screen (#3109). It opens with the first.
 */
export async function openPanels(first: SettingsSectionId, mock = createMockApi()) {
  const opened = new Set<SettingsSectionId>();
  const panels = (shown: SettingsSectionId) => {
    opened.add(shown);
    return (
      <SnapshotProvider>
        <OrchestratorTokensProvider>
          {[...opened].map((id) => (
            <AppTabPanel key={id} id={id} idPrefix="settings" shown={id === shown}>
              <SettingsSection id={id} />
            </AppTabPanel>
          ))}
        </OrchestratorTokensProvider>
      </SnapshotProvider>
    );
  };
  const { view, rerender } = renderWithApi(panels(first), mock);
  await view;
  await act(async () => {});
  const show = async (id: SettingsSectionId) => {
    await act(async () => rerender(panels(id)));
    await act(async () => {});
  };
  return { mock, show };
}
