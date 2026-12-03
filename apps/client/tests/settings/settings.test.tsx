// #2061 T102: the settings dialog: switches saved per daemon, "PR status off", the save refusal
// (`io_failed`), the Jira token (one way) and the label mapping that names an issue's branch.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId, projectId } from "@micold/protocol";
import { SettingsDialog } from "../../src/features/settings/SettingsDialog";
import { Sidebar } from "../../src/features/sidebar/Sidebar";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);
const flip = (el: Parameters<typeof fireEvent>[0], value: boolean) => act(async () => fireEvent(el, "valueChange", value));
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

describe("settings (#2061 M5d)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("saves a flipped switch on its daemon and shows the answer", async () => {
    const mock = await openSettings();
    const jira = screen.getAllByRole("switch", { name: "Jira" })[0]!;
    expect(jira.props.accessibilityState?.checked ?? jira.props.value).toBeFalsy();
    await flip(jira, true);
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).jira).toBe(true);
    expect(screen.getByText("Jira tokens")).toBeTruthy();
  });

  it("shows PR status off while the daemon has it off", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { pullRequests: false });
    await openSettings(mock);
    expect(screen.getByTestId("settings-pr-off")).toHaveTextContent("PR status off");
  });

  it("says why a save was refused and leaves the switch where it was", async () => {
    const mock = createMockApi();
    mock.control.failSettingsSave(true);
    await openSettings(mock);
    await flip(screen.getAllByRole("switch", { name: "Jira" })[0]!, true);
    expect(screen.getByRole("alert")).toHaveTextContent("Not saved: The daemon refused: a file operation failed.");
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).jira).toBe(false);
  });

  it("saves a Jira token without keeping it in the field, and removes it", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { jira: true });
    await openSettings(mock);
    const field = screen.getAllByLabelText(/^Jira API token for /)[0]!;
    await act(async () => fireEvent.changeText(field, "ATATT3x"));
    await press(screen.getAllByRole("button", { name: /^Save Jira token for / })[0]!);
    expect(await mock.api.orchestrator.getJiraToken(daemonId("d1"), projectId("d1-p1"))).toBe(true);
    expect(screen.getAllByLabelText(/^Jira API token for /)[0]!.props.value).toBe("");
    expect(screen.getAllByText("A token is saved").length).toBeGreaterThan(0);
    await press(screen.getAllByRole("button", { name: /^Remove Jira token for / })[0]!);
    expect(await mock.api.orchestrator.getJiraToken(daemonId("d1"), projectId("d1-p1"))).toBe(false);
  });

  it("edits the label mapping, refuses a repeated label before sending, and names a worktree branch from it", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    await press(screen.getAllByRole("button", { name: "Add label" })[0]!);
    const save = () => screen.getAllByRole("button", { name: "Save label mapping" })[0]!;
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Label 4")[0]!, "Bug"));
    expect(screen.getByTestId("settings-labels-problem")).toHaveTextContent("A label may appear once.");
    expect(save()).toBeDisabled();
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Label 4")[0]!, "question"));
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Type 4")[0]!, "docs"));
    await press(save());
    expect(await mock.api.orchestrator.getLabelMapping(daemonId("d1"))).toContainEqual({ label: "question", type: "docs" });
  });

  it("types an issue's branch by the daemon's own mapping", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.setLabelMapping(daemonId("d1"), [{ label: "bug", type: "chore" }]);
    const { view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    await press(screen.getByRole("button", { name: "New worktree in project-11" }));
    await press(screen.getByRole("radio", { name: "From a GitHub issue" }));
    await press(within(screen.getByTestId("new-worktree-dialog")).getByRole("radio", { name: /Login crashes on an empty password/ }));
    expect(screen.getByTestId("worktree-branch-name").props.value).toBe("chore/42_login-crashes-on-an-empty-password");
  });
});
