// #2061 M6a2: a project's setup command in the sidebar's Setup dialog: set and cleared, run and stopped
// per worktree, its state and live output shown, a failed run flagged; en and pl.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";
import { projectAction } from "../../../support/sidebar";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) =>
  act(async () => fireEvent.press(el));
const type = (el: Parameters<typeof fireEvent.changeText>[0], text: string) =>
  act(async () => fireEvent.changeText(el, text));

async function openSetup() {
  const mock = createMockApi();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Sidebar />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  await projectAction("project-setup-action");
  await act(async () => {});
  return screen.getByTestId("project-setup-dialog");
}

describe("project setup (#2061 M6a2)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  afterEach(() => localeStore.getState().setLocale("en"));

  it("saves a command, reads it back when reopened, and clears it", async () => {
    const dialog = await openSetup();
    expect(within(dialog).getByText("No setup command.")).toBeTruthy();
    await type(within(dialog).getByLabelText("Setup command"), "mise install");
    await press(within(dialog).getByLabelText("Save setup command"));
    expect(within(dialog).getByText("Saved.")).toBeTruthy();
    await press(within(dialog).getByTestId("project-setup-close"));
    await projectAction("project-setup-action");
    await act(async () => {});
    expect(
      within(screen.getByTestId("project-setup-dialog")).getByLabelText(
        "Setup command",
      ).props.value,
    ).toBe("mise install");
    await press(
      within(screen.getByTestId("project-setup-dialog")).getByLabelText(
        "Clear setup command",
      ),
    );
    expect(
      within(screen.getByTestId("project-setup-dialog")).getByText(
        "No setup command.",
      ),
    ).toBeTruthy();
  });

  it("cannot run without a command; runs once saved and shows the state and the output", async () => {
    const dialog = await openSetup();
    const run = () => within(dialog).getAllByLabelText(/^Run setup in /)[0]!;
    expect(run()).toBeDisabled();
    await type(within(dialog).getByLabelText("Setup command"), "mise install");
    await press(within(dialog).getByLabelText("Save setup command"));
    expect(within(dialog).getAllByText("Not run").length).toBeGreaterThan(0);
    await press(run());
    await act(async () => {});
    expect(within(dialog).getAllByText("Set up").length).toBe(1);
    expect(within(dialog).getByText("$ mise install")).toBeTruthy();
    expect(within(dialog).getByText("Exited with status 0.")).toBeTruthy();
    expect(within(dialog).queryByRole("alert")).toBeNull();
  });

  it("flags a failed run where its worktree is listed", async () => {
    const dialog = await openSetup();
    await type(within(dialog).getByLabelText("Setup command"), "exit 1 # fail");
    await press(within(dialog).getByLabelText("Save setup command"));
    await press(within(dialog).getAllByLabelText(/^Run setup in /)[0]!);
    await act(async () => {});
    expect(within(dialog).getByText("Setup failed")).toBeTruthy();
    expect(within(dialog).getByRole("alert")).toHaveTextContent(
      /^Setup failed in .*\. Its output says why\.$/,
    );
    expect(within(dialog).getByText("Exited with status 1.")).toBeTruthy();
  });

  it("stops a run in progress and refuses a second run meanwhile", async () => {
    const dialog = await openSetup();
    await type(within(dialog).getByLabelText("Setup command"), "sleep 30");
    await press(within(dialog).getByLabelText("Save setup command"));
    await press(within(dialog).getAllByLabelText(/^Run setup in /)[0]!);
    await act(async () => {});
    expect(within(dialog).getByText("Setting up…")).toBeTruthy();
    expect(
      within(dialog).getAllByLabelText(/^Run setup in /)[0]!,
    ).toBeDisabled();
    await press(within(dialog).getAllByLabelText(/^Stop setup in /)[0]!);
    await act(async () => {});
    expect(within(dialog).getByText("Setup stopped")).toBeTruthy();
    expect(within(dialog).getByText("Stopped.")).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    const dialog = await openSetup();
    expect(
      within(dialog).getByLabelText("Polecenie konfiguracji"),
    ).toBeTruthy();
    expect(
      within(dialog).getByText("Brak polecenia konfiguracji."),
    ).toBeTruthy();
    await type(
      within(dialog).getByLabelText("Polecenie konfiguracji"),
      "mise install",
    );
    await press(within(dialog).getByLabelText("Zapisz polecenie konfiguracji"));
    await press(
      within(dialog).getAllByLabelText(/^Uruchom konfigurację w /)[0]!,
    );
    await act(async () => {});
    expect(within(dialog).getByText("Skonfigurowano")).toBeTruthy();
  });
});
