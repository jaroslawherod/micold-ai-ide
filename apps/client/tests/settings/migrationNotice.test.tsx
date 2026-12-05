// #2126 T055 (US4): a daemon's token moved into the orchestrator is announced once, with its name
// and projects, in English and Polish; once dismissed it does not come back.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { GithubTokenEntry } from "@micold/protocol";
import { SettingsDialog } from "../../src/features/settings/SettingsDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);

const moved: GithubTokenEntry = { id: "t1", name: "daemon-d1", owner: null, saved: true, mappedProjects: ["remote:github.com/acme/app"] };
const own: GithubTokenEntry = { id: "t2", name: "acme", owner: "acme", saved: true, mappedProjects: [] };

async function openSettings(tokens: GithubTokenEntry[]) {
  const mock = createMockApi();
  jest.spyOn(mock.api.orchestrator, "listGithubTokens").mockResolvedValue(tokens);
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsDialog visible onDismiss={() => undefined} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return view;
}

describe("migration notice (#2126 T055)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("names the moved token and its projects, and goes once dismissed", async () => {
    await openSettings([moved, own]);
    const notice = screen.getByTestId("settings-migration-notice");
    expect(notice).toHaveTextContent(/orchestrator's token daemon-d1, used by remote:github\.com\/acme\/app/);
    expect(notice).not.toHaveTextContent(/acme,/);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Got it" })));
    expect(screen.queryByTestId("settings-migration-notice")).toBeNull();
  });

  it("shows nothing without a moved token", async () => {
    await openSettings([own]);
    expect(screen.queryByTestId("settings-migration-notice")).toBeNull();
  });

  it("is translated into Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings([{ ...moved, name: "daemon-d2", mappedProjects: [] }]);
    expect(screen.getByTestId("settings-migration-notice")).toHaveTextContent(/tokenem orkiestratora daemon-d2, używanym przez: jeszcze żaden projekt/);
  });
});
