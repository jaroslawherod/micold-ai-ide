// #2175 (US13, FR-045): a daemon's own default environment allowlist is shown and edited in its
// Settings section, saved to the daemon's configuration, with a reserved name refused in the
// client's own words, a read-only daemon shown read only, and every string in en and pl.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { SettingsDialog } from "../../src/features/settings/SettingsDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));
const d1 = daemonId("d1");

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

describe("daemon-wide environment allowlist (#2175, FR-045)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the daemon's default list, adds a name through the daemon and removes it again", async () => {
    const mock = await openSettings();
    const set = jest.spyOn(mock.api.orchestrator, "setDaemonEnvAllowlist");
    const box = () => screen.getByTestId("daemon-env-allowlist-d1");
    expect(within(box()).getByText("Variables for every project of this daemon")).toBeTruthy();
    await type("Variable name for workstation", "  AWS_PROFILE ");
    await press(screen.getByRole("button", { name: "Add variable to workstation" }));
    expect(set).toHaveBeenLastCalledWith(d1, ["AWS_PROFILE"]);
    expect(within(box()).getByText("AWS_PROFILE")).toBeTruthy();
    expect(screen.getByLabelText("Variable name for workstation").props.value).toBe("");
    // Read back from the daemon, not kept by the client.
    expect(await mock.api.orchestrator.getDaemonEnvAllowlist(d1)).toEqual({ editable: true, names: ["AWS_PROFILE"] });
    await press(screen.getByRole("button", { name: "Remove AWS_PROFILE from workstation" }));
    expect(set).toHaveBeenLastCalledWith(d1, []);
    expect(within(box()).queryByText("AWS_PROFILE")).toBeNull();
  });

  it("shows a reserved or malformed name's refusal in its own words and keeps the field", async () => {
    const mock = await openSettings();
    await type("Variable name for workstation", "GITHUB_TOKEN");
    await press(screen.getByRole("button", { name: "Add variable to workstation" }));
    expect(screen.getAllByText(/set by the daemon or carries a credential/).length).toBeGreaterThan(0);
    expect(screen.getByLabelText("Variable name for workstation").props.value).toBe("GITHUB_TOKEN");
    expect((await mock.api.orchestrator.getDaemonEnvAllowlist(d1)).names).toEqual([]);
  });

  it("shows the list read only for a daemon whose configuration is set elsewhere", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.setDaemonEnvAllowlist(d1, ["KEPT_NAME"]);
    mock.control.setStartupEditable(d1, false);
    await openSettings(mock);
    const box = screen.getByTestId("daemon-env-allowlist-d1");
    expect(within(box).getByText(/set where it is provisioned/)).toBeTruthy();
    expect(within(box).getByText("KEPT_NAME")).toBeTruthy();
    expect(within(box).queryByRole("button", { name: "Add variable to workstation" })).toBeNull();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    const box = screen.getByTestId("daemon-env-allowlist-d1");
    expect(within(box).getByText("Zmienne dla każdego projektu tego demona")).toBeTruthy();
    expect(within(box).getByRole("button", { name: "Dodaj zmienną do workstation" })).toBeTruthy();
  });
});
