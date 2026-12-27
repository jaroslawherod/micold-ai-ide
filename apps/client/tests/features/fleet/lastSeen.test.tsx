// 2174 T066 (US4 scenario 7, FR-017): every last-seen time in Settings reads as a relative time
// through RelativeTime, with the full date and time in its tooltip, never `toLocaleString()`. The
// daemon connections are the only list that carries one: the GitHub and Jira token lists show no time.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsSections } from "../../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.setTimeout(20_000);

/** The mock registry's last-seen time, Unix seconds. */
const SEEN = 1_700_000_000;

async function open() {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsSections sections={["daemons", "integrations", "tokens"]} />
    </SnapshotProvider>,
    createMockApi(),
  );
  await view;
  await act(async () => {});
}

describe("last seen in Settings", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(Date, "now").mockReturnValue((SEEN + 3 * 3600) * 1000);
  });
  afterEach(() => jest.restoreAllMocks());

  it("reads a daemon's last-seen time as relative, with the full time in its tooltip", async () => {
    const toLocaleString = jest.spyOn(Date.prototype, "toLocaleString");
    await open();
    const row = within(screen.getByTestId("daemon-row-d1"));
    expect(row.getByText(/Last seen/)).toBeTruthy();
    const seen = row.getByTestId("daemon-last-seen-d1");
    expect(seen).toHaveTextContent("3 hours ago");
    await act(async () => fireEvent(seen, "focus"));
    const full = new Intl.DateTimeFormat("en", { dateStyle: "medium", timeStyle: "short" }).format(new Date(SEEN * 1000));
    expect(screen.getByTestId("tooltip")).toHaveTextContent(full);
    expect(toLocaleString).not.toHaveBeenCalled();
  });

  it("shows no absolute date anywhere in the token lists", async () => {
    await open();
    const year = String(new Date(SEEN * 1000).getUTCFullYear());
    for (const id of ["settings-orchestrator-tokens"]) expect(screen.getByTestId(id)).not.toHaveTextContent(new RegExp(year));
  });
});
