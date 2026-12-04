// #2061 T224 (M6a3): a daemon's start script in the settings dialog: the daemon's own policy line,
// how the last run went, the output of a run that went wrong, a restart note, a refresh, Polish.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { SettingsDialog } from "../../src/features/settings/SettingsDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));

async function openSettings(mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsDialog visible onDismiss={() => undefined} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

const d1 = daemonId("d1");
const policy = "script /srv/start.sh, shell /bin/sh, timeout 300 s, on_failure Warn, run OncePerContainer, export_env true";

describe("start script (#2061 M6a3)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("says a daemon without a start script has none", async () => {
    await openSettings();
    expect(screen.getByTestId("settings-startup-d1")).toBeTruthy();
    expect(screen.getAllByText("This daemon has no start script.").length).toBeGreaterThan(0);
    expect(screen.queryByTestId("startup-policy-d1")).toBeNull();
  });

  it("shows the policy line and that it has not run", async () => {
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: false });
    await openSettings(mock);
    expect(screen.getByTestId("startup-policy-d1").props.children).toBe(policy);
    expect(screen.getByText("It has not run in this start.")).toBeTruthy();
  });

  it("shows a run that went wrong with its reason and its output", async () => {
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: false, last: { outcome: "warned", reason: { kind: "exit", detail: "3" }, finishedAt: 1_700_000_000, output: ["npm ERR! 404", "done"] } });
    await openSettings(mock);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("failed, the daemon serves (exit status 3)");
    expect(screen.getByTestId("startup-output-d1").props.children).toBe("npm ERR! 404\ndone");
  });

  it("shows a run that went well without output", async () => {
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: false, last: { outcome: "ok", finishedAt: 1_700_000_000, output: [] } });
    await openSettings(mock);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("Last run: ran,");
    expect(screen.queryByTestId("startup-output-d1")).toBeNull();
  });

  it("names a timeout and a missing file", async () => {
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, restartNeeded: false, last: { outcome: "failed", reason: { kind: "timeout" }, finishedAt: 1, output: [] } });
    await openSettings(mock);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("failed, the daemon refused to start (timed out)");
    mock.control.setStartup(d1, { configured: true, restartNeeded: false, last: { outcome: "failed", reason: { kind: "file_missing", detail: "/etc/start.sh" }, finishedAt: 1, output: [] } });
    await press(screen.getAllByLabelText("Refresh start script")[0]!);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("file unreadable: /etc/start.sh");
    mock.control.setStartup(d1, { configured: true, restartNeeded: false, last: { outcome: "failed", reason: { kind: "spawn", detail: "no such shell" }, finishedAt: 1, output: [] } });
    await press(screen.getAllByLabelText("Refresh start script")[0]!);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("could not start: no such shell");
  });

  it("tells that a restart applies a changed configuration, and refreshes", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    expect(screen.queryByTestId("startup-restart-d1")).toBeNull();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: true });
    await press(screen.getAllByLabelText("Refresh start script")[0]!);
    expect(screen.getByTestId("startup-restart-d1")).toBeTruthy();
    expect(screen.getByTestId("startup-policy-d1")).toBeTruthy();
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: false, last: { outcome: "failed", reason: { kind: "signal", detail: "9" }, finishedAt: 1_700_000_000, output: [] } });
    await openSettings(mock);
    expect(screen.getAllByText("Skrypt startowy").length).toBeGreaterThan(0);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("nie powiódł się, demon odmówił startu (sygnał 9)");
  });
});
