// #1952 US2 (FR-007, FR-011, SC-003): each daemon's row in Settings shows whether Claude Code is
// signed in there and by which method, the reason when the state is unknown, and a link to the setup
// docs. A state older than five minutes carries its check time and a refresh; a daemon that never
// reported reads as unknown, never as signed in.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { CLAUDE_STATE_CAPABILITY, daemonId, type ClaudeStateReport } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsSections } from "../../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { CLAUDE_SETUP_DOCS_URL } from "../../../src/platform/docs";
import { openExternalLink } from "../../../src/platform/openLink";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("../../../src/platform/openLink", () => ({ openExternalLink: jest.fn() }));
jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.setTimeout(20_000);

/** The test's wall clock, Unix seconds. */
const NOW = 1_700_000_000;
const MINUTE = 60;
const d1 = daemonId("d1");

async function open(report: ClaudeStateReport | null, capabilities = [CLAUDE_STATE_CAPABILITY]) {
  const mock = createMockApi();
  mock.control.setClaudeState(d1, report);
  mock.control.setCapabilities(d1, capabilities);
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
    const { row } = await open({ state: "signed_out", checked_at: NOW - MINUTE });
    expect(row.getByTestId("daemon-claude-d1")).toHaveTextContent("Claude Code: not signed in");
    await act(async () => fireEvent.press(row.getByRole("link", { name: "How to set up Claude Code on a daemon" })));
    expect(openExternalLink).toHaveBeenCalledWith(CLAUDE_SETUP_DOCS_URL);
    // A user who has just signed in need not wait five minutes to see it.
    expect(row.getByRole("button", { name: "Check Claude Code on workstation again" })).toBeTruthy();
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

  it("counts a check exactly five minutes old as fresh (FR-011: at most 5 minutes)", async () => {
    const { row } = await open({ state: "signed_in", method: "own_sign_in", checked_at: NOW - 5 * MINUTE });
    expect(row.queryByTestId("daemon-claude-checked-d1")).toBeNull();
    expect(row.queryByRole("button", { name: "Check Claude Code on workstation again" })).toBeNull();
  });

  it("counts a check just over five minutes old as stale", async () => {
    const { row } = await open({ state: "signed_in", method: "own_sign_in", checked_at: NOW - 5 * MINUTE - 1 });
    expect(row.getByTestId("daemon-claude-checked-d1")).toBeTruthy();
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

  it("counts a check it just ran as fresh, whatever the daemon's clock says", async () => {
    const { mock, row } = await open({ state: "signed_in", method: "own_sign_in", checked_at: NOW - 10 * MINUTE });
    // The daemon's clock runs an hour behind the browser's.
    const refresh = jest.spyOn(mock.api.orchestrator, "refreshClaudeState").mockResolvedValue({ state: "signed_in", method: "own_sign_in", checked_at: NOW - 60 * MINUTE });
    await act(async () => fireEvent.press(row.getByRole("button", { name: "Check Claude Code on workstation again" })));
    expect(refresh).toHaveBeenCalledWith(d1);
    expect(row.queryByTestId("daemon-claude-checked-d1")).toBeNull();
    expect(row.queryByRole("button", { name: "Check Claude Code on workstation again" })).toBeNull();
  });

  it("offers no check on a daemon too old to run one", async () => {
    const { row } = await open(null, []);
    expect(row.getByTestId("daemon-claude-d1")).toHaveTextContent("Claude Code: unknown (not checked yet)");
    expect(row.queryByRole("button", { name: "Check Claude Code on workstation again" })).toBeNull();
  });

  it("reads a daemon that never reported as unknown, never as signed in, and offers a check", async () => {
    const { row } = await open(null);
    expect(row.getByTestId("daemon-claude-d1")).toHaveTextContent("Claude Code: unknown (not checked yet)");
    expect(row.getByTestId("daemon-claude-d1")).not.toHaveTextContent(/signed in/);
    expect(row.getByRole("button", { name: "Check Claude Code on workstation again" })).toBeTruthy();
  });
});
