// #3074 T026 (FR-015, contracts/ui.md): the places that need a daemon show the message while none is online,
// in place of a form or an empty list.
import React, { type ReactElement } from "react";
import { Text } from "react-native";
import { act, screen } from "@testing-library/react-native";
import { daemonId, projectId, type ProvisionedSummary, type Snapshot } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Overview } from "../../../src/features/platform/overview/Overview";
import { SettingsSection } from "../../../src/features/platform/settings/SettingsPage";
import { useSessionActions } from "../../../src/features/platform/shell/useSessionActions";
import { Sidebar } from "../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { NewSessionDialog } from "../../../src/features/sessions/NewSessionDialog";
import { AddProjectDialog } from "../../../src/features/workspaces/AddProjectDialog";
import { localeStore } from "../../../src/i18n/localeStore";
import { WithBar } from "../../support/bar";
import { expectFailed, expectLoading, holdFirst } from "../../support/reads";
import { renderWithApi } from "../../support/renderWithApi";
import { openPanels } from "../../support/settings";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

const starting: ProvisionedSummary = { id: "prov-a", name: "daemon-a", kind: "kubernetes", desired: "running", state: "starting" };

async function show(ui: ReactElement, over: { provisioned?: ProvisionedSummary[]; daemons?: Snapshot["daemons"]; projects?: Snapshot["projects"] } = {}) {
  const mock = createMockApi();
  const { seq } = await mock.api.orchestrator.getSnapshot();
  jest.spyOn(mock.api.orchestrator, "getSnapshot").mockResolvedValue({ seq, daemons: over.daemons ?? [], projects: over.projects ?? [], locations: [], sessions: [], provisioned: over.provisioned ?? [starting] });
  const { view } = renderWithApi(<SnapshotProvider>{ui}</SnapshotProvider>, mock);
  await view;
  await act(async () => {});
  const link = () => act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "daemon", value: { id: daemonId("prov-a"), name: "daemon-a", status: "online" } } }));
  return { mock, link };
}
const nothing = () => undefined;

describe("without an online daemon (#3074)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("Add project shows the message in place of its form, and the form once a daemon is online", async () => {
    const { link } = await show(<AddProjectDialog onDismiss={nothing} onAdded={nothing} />);
    expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
    expect(screen.queryByTestId("add-project-url")).toBeNull();
    expect(screen.queryByRole("button", { name: "Add" })).toBeNull();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeEnabled();
    await link();
    expect(screen.queryByTestId("no-daemon-waiting")).toBeNull();
    expect(screen.getByTestId("add-project-url")).toBeEnabled();
  });

  it("New session shows the message, says that a project is needed, and that the connection is lost", async () => {
    const { mock, link } = await show(<NewSessionDialog visible onDismiss={nothing} onCreated={nothing} />);
    expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
    await link();
    expect(screen.getByText("Add a project first.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
    await act(async () => mock.control.dropConnection());
    expect(screen.getByText("The connection is lost. Sessions can be started once it is back.")).toBeTruthy();
  });

  it("the Overview shows the message in place of its empty state and of what could be added", async () => {
    const overview = (
      <WithBar>
        <Overview wide estimatedWidth={1000} />
      </WithBar>
    );
    const { link } = await show(overview);
    expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
    expect(screen.queryByText("No worktrees to show.")).toBeNull();
    expect(screen.queryByRole("button", { name: "Add project" })).toBeNull();
    await link();
    expect(screen.getByText("No worktrees to show.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add project" })).toBeTruthy();
  });

  it("the sidebar says the state in a few words, and announces no error", async () => {
    const failed: ProvisionedSummary = { ...starting, state: "failed", failure: { step: "await_pod", cause: "internal", reason: "no room", elapsed_ms: 1 } };
    const { link } = await show(<Sidebar />, { provisioned: [failed] });
    expect(screen.getByTestId("sidebar-no-daemon")).toHaveTextContent("Micold could not start its workspace");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByText("No daemons are connected yet.")).toBeNull();
    await link();
    expect(screen.queryByTestId("sidebar-no-daemon")).toBeNull();
  });

  // FR-015, story 1 scenario 4: a coordinator's daemon takes no work of a person.
  describe("while only a coordinator's daemon is online", () => {
    const failed: ProvisionedSummary = { ...starting, state: "failed", failure: { step: "await_pod", cause: "internal", reason: "no room", elapsed_ms: 1 } };
    const coordinator: ProvisionedSummary = { ...starting, id: "prov-c", name: "daemon-c", state: "running", role: "coordinator" };
    const over = { provisioned: [coordinator, failed], daemons: [{ id: daemonId("prov-c"), name: "daemon-c", status: "online" as const }] };

    it("Add project shows why the user's daemon failed, and then adds to that one alone", async () => {
      const { link } = await show(<AddProjectDialog onDismiss={nothing} onAdded={nothing} />, over);
      expect(screen.getByTestId("no-daemon-failed")).toHaveTextContent(/no room/);
      expect(screen.queryByTestId("add-project-url")).toBeNull();
      await link();
      expect(screen.getByTestId("add-project-url")).toBeEnabled();
      expect(screen.queryByText("daemon-c")).toBeNull();
    });

    it("Add project checks the user's daemon first, also when a coordinator's with a project is listed before it", async () => {
      const coordinators = { id: daemonId("prov-c"), name: "daemon-c", status: "online" as const };
      const users = { id: daemonId("prov-a"), name: "daemon-a", status: "online" as const };
      const projects = [{ id: projectId("p"), daemonId: daemonId("prov-c"), name: "p" }];
      await show(<AddProjectDialog onDismiss={nothing} onAdded={nothing} />, { provisioned: [coordinator, { ...starting, state: "running" }], daemons: [coordinators, users], projects });
      expect(screen.getByRole("radio", { name: "daemon-a" })).toBeChecked();
      expect(screen.getByRole("radio", { name: "daemon-c" })).not.toBeChecked();
    });

    it("Add project checks the coordinator's daemon while it is the only one online", async () => {
      await show(<AddProjectDialog onDismiss={nothing} onAdded={nothing} />, {
        ...over,
        projects: [{ id: projectId("p"), daemonId: daemonId("prov-c"), name: "p" }],
      });
      expect(screen.getByTestId("add-project-url")).toBeEnabled();
    });

    it("New session shows it in place of 'Add a project first.'", async () => {
      await show(<NewSessionDialog visible onDismiss={nothing} onCreated={nothing} />, over);
      expect(screen.getByTestId("no-daemon-failed")).toHaveTextContent(/no room/);
      expect(screen.queryByText("Add a project first.")).toBeNull();
    });

    it("the New session button says why it is disabled, until the user's daemon is online", async () => {
      function Reason() {
        return <Text testID="reason">{useSessionActions({ onOpen: nothing, onCreated: nothing }).noDaemon ?? "enabled"}</Text>;
      }
      const { link } = await show(<Reason />, over);
      expect(screen.getByTestId("reason")).toHaveTextContent("Micold could not start its workspace");
      await link();
      expect(screen.getByTestId("reason")).toHaveTextContent("enabled");
    });

    // docs/user-guide/coordinators.md: a person starts sessions on a coordinator's daemon, as its units.
    it("the New session button works once there is a project on the coordinator's daemon", async () => {
      function Reason() {
        return <Text testID="reason">{useSessionActions({ onOpen: nothing, onCreated: nothing }).noDaemon ?? "enabled"}</Text>;
      }
      await show(<Reason />, { ...over, projects: [{ id: projectId("p-c"), daemonId: daemonId("prov-c"), name: "app" }] });
      expect(screen.getByTestId("reason")).toHaveTextContent("enabled");
    });
  });

  it("Settings, Integrations shows the message", async () => {
    await show(<SettingsSection id="integrations" />);
    expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
  });
});

// #3109 (FR-008).
it("Settings, Integrations and Tokens show an indicator until the daemons are known, and why they are not", async () => {
  localeStore.getState().setLocale("en");
  const mock = createMockApi();
  const read = holdFirst(mock, "getSnapshot");
  const { show: open } = await openPanels("integrations", mock);
  expectLoading("settings-integrations", "Integrations");
  await open("tokens");
  expectLoading("settings-tokens-daemons", "GitHub token");
  await read.fail();
  expectFailed("settings-tokens-daemons", "GitHub token");
  await open("integrations");
  expectFailed("settings-integrations", "Integrations");
});
