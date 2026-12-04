// #2061 T203 (M6a1): a daemon's environment-include settings in the settings dialog: shown as the
// daemon holds them, saved together, the clamped timeout shown as kept, a refusal shown.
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
const type = (el: Parameters<typeof fireEvent.changeText>[0], text: string) => act(async () => fireEvent.changeText(el, text));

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

describe("environment include settings (#2061 M6a1)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the daemon's values and saves the three together", async () => {
    const mock = await openSettings();
    expect(screen.getAllByLabelText("Script path")[0]!.props.value).toBe("/home/user/.bashrc");
    expect(screen.getAllByLabelText("Timeout (seconds)")[0]!.props.value).toBe("10");
    await type(screen.getAllByLabelText("Script path")[0]!, "/home/user/.profile");
    await type(screen.getAllByLabelText("Timeout (seconds)")[0]!, "30");
    await press(screen.getAllByLabelText("Save environment include")[0]!);
    expect(await mock.api.orchestrator.getSettings(daemonId("d1"))).toMatchObject({ envIncludeEnabled: true, envIncludeScriptPath: "/home/user/.profile", envIncludeTimeoutSecs: 30 });
  });

  it("shows the timeout the daemon kept when it clamped the one sent", async () => {
    await openSettings();
    await type(screen.getAllByLabelText("Timeout (seconds)")[0]!, "500");
    await press(screen.getAllByLabelText("Save environment include")[0]!);
    expect(screen.getAllByLabelText("Timeout (seconds)")[0]!.props.value).toBe("60");
  });

  it("does not send a timeout that is not a whole number, and says so", async () => {
    const mock = await openSettings();
    await type(screen.getAllByLabelText("Timeout (seconds)")[0]!, "ten");
    expect(screen.getByText("Enter the timeout as a whole number of seconds.")).toBeTruthy();
    await press(screen.getAllByLabelText("Save environment include")[0]!);
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).envIncludeTimeoutSecs).toBe(10);
  });

  it("lets a disabled include be saved with an invalid timeout, sending the last valid one", async () => {
    const mock = await openSettings();
    await type(screen.getAllByLabelText("Timeout (seconds)")[0]!, "ten");
    await act(async () => fireEvent(screen.getAllByLabelText("Source the script")[0]!, "valueChange", false));
    await press(screen.getAllByLabelText("Save environment include")[0]!);
    expect(await mock.api.orchestrator.getSettings(daemonId("d1"))).toMatchObject({ envIncludeEnabled: false, envIncludeTimeoutSecs: 10 });
  });

  it("says why a save was refused and keeps the daemon's values", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    mock.control.failSettingsSave(true);
    await type(screen.getAllByLabelText("Script path")[0]!, "/x");
    await press(screen.getAllByLabelText("Save environment include")[0]!);
    expect(screen.getByText("Not saved: The daemon refused: a file operation failed.")).toBeTruthy();
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).envIncludeScriptPath).toBe("/home/user/.bashrc");
  });
});
