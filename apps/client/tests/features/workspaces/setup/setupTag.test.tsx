// #2061 M6a2b T217, T218: a worktree row's setup tag in the sidebar ("Setting up…", "Setup failed"),
// one browser notification when a followed run fails (none for a run that had already failed), the
// notification opening the project's Setup, one follow per location shared with the Setup dialog; en and pl.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { ProjectSetupDialog } from "../../../../src/features/workspaces/setup/ProjectSetupDialog";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { showNotification } from "../../../../src/platform/notify";
import { renderWithApi } from "../../../support/renderWithApi";
import { projectAction } from "../../../support/sidebar";

jest.mock("../../../../src/platform/notify", () => ({
  ...jest.requireActual("../../../../src/platform/notify"),
  showNotification: jest.fn(),
}));
const notified = showNotification as jest.MockedFunction<typeof showNotification>;

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (el: Parameters<typeof fireEvent.changeText>[0], text: string) => act(async () => fireEvent.changeText(el, text));

async function sidebar(mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Sidebar />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

/** Saves `command` in the first project's Setup and runs it at its first location, leaving the dialog open. */
async function runInDialog(command: string) {
  await projectAction("project-setup-action");
  await act(async () => {});
  const dialog = screen.getByTestId("project-setup-dialog");
  await type(within(dialog).getByLabelText(/^(Setup command|Polecenie konfiguracji)$/), command);
  await press(within(dialog).getByLabelText(/^(Save setup command|Zapisz polecenie konfiguracji)$/));
  await press(within(dialog).getAllByLabelText(/^Run setup in |^Uruchom konfigurację w /)[0]!);
  await act(async () => {});
  return dialog;
}

const close = () => press(screen.getByTestId("project-setup-close"));

describe("setup row tag and failure notification (#2061 M6a2b)", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    notified.mockClear();
  });
  afterEach(() => localeStore.getState().setLocale("en"));

  it("tags a row while its setup runs, and drops the tag once it is stopped", async () => {
    await sidebar();
    expect(screen.queryByTestId("location-setup")).toBeNull();
    await runInDialog("sleep 30");
    await close();
    expect(screen.getByTestId("location-setup")).toHaveTextContent("Setting up…");
    await projectAction("project-setup-action");
    await act(async () => {});
    await press(within(screen.getByTestId("project-setup-dialog")).getAllByLabelText(/^Stop setup in /)[0]!);
    await act(async () => {});
    expect(screen.queryByTestId("location-setup")).toBeNull();
    expect(notified).not.toHaveBeenCalled();
  });

  it("tags a failed run and notifies it once; the notification opens the project's Setup", async () => {
    await sidebar();
    await runInDialog("exit 1 # fail");
    await close();
    const tag = screen.getByTestId("location-setup");
    expect(tag).toHaveTextContent("Setup failed");
    expect(tag.props.accessibilityRole ?? tag.props.role).toBe("alert");
    expect(notified).toHaveBeenCalledTimes(1);
    const [title, body, onClick] = notified.mock.calls[0]!;
    expect(title).toBe("Setup failed");
    expect(body).toMatch(/^Setup failed in default worktree of .+\. Open its Setup to see why\.$/);
    await act(async () => onClick?.());
    expect(screen.getByTestId("project-setup-dialog")).toBeTruthy();
    await act(async () => {});
    expect(notified).toHaveBeenCalledTimes(1);
  });

  it("does not notify a run that had already failed when the page opened", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const project = snap.projects[0]!;
    const location = snap.locations.find((l) => l.projectId === project.id)!;
    await mock.api.orchestrator.setProjectSetup(project.daemonId, project.id, "exit 1 # fail");
    await mock.api.orchestrator.runSetup({ daemon: project.daemonId, project: project.id, location: location.id });
    await act(async () => {});
    await sidebar(mock);
    expect(screen.getByTestId("location-setup")).toHaveTextContent("Setup failed");
    expect(notified).not.toHaveBeenCalled();
  });

  it("opens one follow per location, shared by the row tag and the Setup dialog", async () => {
    const mock = createMockApi();
    const open = jest.spyOn(mock.api.orchestrator, "openSetup");
    await sidebar(mock);
    const rows = open.mock.calls.length;
    expect(rows).toBeGreaterThan(0);
    expect(new Set(open.mock.calls.map(([w]) => w.location)).size).toBe(rows);
    await projectAction("project-setup-action");
    await act(async () => {});
    await close();
    expect(open.mock.calls.length).toBe(rows);
  });

  it("names the default worktree by its label in the Setup dialog rows (2198 M1)", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const project = snap.projects[0]!;
    const locations = snap.locations.filter((l) => l.projectId === project.id);
    const def = locations.find((l) => l.isDefault)!;
    const { view } = renderWithApi(<ProjectSetupDialog project={project} locations={locations} onDismiss={() => {}} />, mock);
    await view;
    await act(async () => {});
    const row = screen.getByTestId(`setup-location-${def.id}`);
    expect(within(row).getByText("default worktree")).toBeTruthy();
    expect(within(row).queryByText(def.name)).toBeNull();
    expect(within(row).getByLabelText("Run setup in default worktree")).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await sidebar();
    await runInDialog("exit 1 # fail");
    await close();
    expect(screen.getByTestId("location-setup")).toHaveTextContent("Konfiguracja nie powiodła się");
    expect(notified.mock.calls[0]![1]).toMatch(/^Konfiguracja w .+ \(.+\) nie powiodła się\./);
  });
});
