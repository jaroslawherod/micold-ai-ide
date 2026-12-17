// #1952 US2 (FR-007, FR-011, SC-003): each daemon's row in Settings shows whether Claude Code is
// signed in there and by which method, the reason when the state is unknown, and a link to the setup
// docs. A state older than five minutes carries its check time and a refresh; a daemon that never
// reported reads as unknown, never as signed in.
import React from "react";
import { Linking } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { daemonId, type ClaudeStateReport } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsSections } from "../../src/features/settings/SettingsPage";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { CLAUDE_SETUP_DOCS_URL } from "../../src/platform/docs";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);
jest.setTimeout(20_000);

/** The test's wall clock, Unix seconds. */
const NOW = 1_700_000_000;
const MINUTE = 60;
const d1 = daemonId("d1");

async function open(report: ClaudeStateReport | null) {
  const mock = createMockApi();
  mock.control.setClaudeState(d1, report);
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsSections sections={["daemons"]} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, row: within(screen.getByTestId("daemon-row-d1")) };
}

describe("Claude state in Settings", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(Date, "now").mockReturnValue(NOW * 1000);
  });
  afterEach(() => jest.restoreAllMocks());

  it("shows a signed-in daemon's method, with no refresh while the check is fresh", async () => {
    const { row } = await open({ state: "signed_in", method: "bedrock", checked_at: NOW - MINUTE });
    expect(row.getByTestId("daemon-claude-d1")).toHaveTextContent("Claude Code: signed in (Amazon Bedrock)");
    expect(row.queryByRole("button", { name: /Check Claude Code/ })).toBeNull();
    expect(row.queryByTestId("daemon-claude-checked-d1")).toBeNull();
  });

  it("shows a signed-out daemon as not signed in, with a link to the setup docs", async () => {
    const open_ = jest.spyOn(Linking, "openURL").mockResolvedValue(undefined);
    const { row } = await open({ state: "signed_out", checked_at: NOW - MINUTE });
    expect(row.getByTestId("daemon-claude-d1")).toHaveTextContent("Claude Code: not signed in");
    await act(async () => fireEvent.press(row.getByRole("link", { name: "How to set up Claude Code on a daemon" })));
    expect(open_).toHaveBeenCalledWith(CLAUDE_SETUP_DOCS_URL);
  });

  it("shows an unknown state with its reason", async () => {
    const { row } = await open({ state: "unknown", reason: "not installed", checked_at: NOW - MINUTE });
    expect(row.getByTestId("daemon-claude-d1")).toHaveTextContent("Claude Code: unknown (not installed)");
  });

  it("shows the check time and a refresh when the check is over five minutes old", async () => {
    const { row } = await open({ state: "signed_in", method: "own_sign_in", checked_at: NOW - 10 * MINUTE });
    expect(row.getByTestId("daemon-claude-checked-d1")).toHaveTextContent("10 minutes ago");
    expect(row.getByRole("button", { name: "Check Claude Code on workstation again" })).toBeTruthy();
  });

  it("runs the check again on refresh and shows its answer", async () => {
    const { mock, row } = await open({ state: "signed_out", checked_at: NOW - 10 * MINUTE });
    // The daemon was signed in since; only a new check tells.
    mock.control.setClaudeState(d1, { state: "signed_in", method: "api_key", checked_at: NOW - 10 * MINUTE });
    await act(async () => fireEvent.press(row.getByRole("button", { name: "Check Claude Code on workstation again" })));
    expect(row.getByTestId("daemon-claude-d1")).toHaveTextContent("Claude Code: signed in (API key)");
    expect(row.queryByTestId("daemon-claude-checked-d1")).toBeNull();
  });

  it("reads a daemon that never reported as unknown, never as signed in, and offers a check", async () => {
    const { row } = await open(null);
    expect(row.getByTestId("daemon-claude-d1")).toHaveTextContent("Claude Code: unknown (not checked yet)");
    expect(row.getByTestId("daemon-claude-d1")).not.toHaveTextContent(/signed in/);
    expect(row.getByRole("button", { name: "Check Claude Code on workstation again" })).toBeTruthy();
  });
});
