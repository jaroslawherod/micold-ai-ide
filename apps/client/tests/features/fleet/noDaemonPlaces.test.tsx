// #3074 T026 (FR-015, contracts/ui.md): the places that need a daemon show the message while none is online,
// in place of a form or an empty list.
import React, { type ReactElement } from "react";
import { act, screen } from "@testing-library/react-native";
import { daemonId, type ProvisionedSummary } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Overview } from "../../../src/features/platform/overview/Overview";
import { SettingsSections } from "../../../src/features/platform/settings/SettingsPage";
import { Sidebar } from "../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { NewSessionDialog } from "../../../src/features/sessions/NewSessionDialog";
import { AddProjectDialog } from "../../../src/features/workspaces/AddProjectDialog";
import { localeStore } from "../../../src/i18n/localeStore";
import { WithBar } from "../../support/bar";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

const starting: ProvisionedSummary = { id: "prov-a", name: "daemon-a", kind: "kubernetes", desired: "running", state: "starting" };

async function show(ui: ReactElement, over: { provisioned?: ProvisionedSummary[] } = {}) {
  const mock = createMockApi();
  const { seq } = await mock.api.orchestrator.getSnapshot();
  jest.spyOn(mock.api.orchestrator, "getSnapshot").mockResolvedValue({ seq, daemons: [], projects: [], locations: [], sessions: [], provisioned: over.provisioned ?? [starting] });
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
    expect(screen.getByRole("button", { name: "Add" })).toBeDisabled();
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

  it("Settings, Integrations shows the message", async () => {
    await show(<SettingsSections sections={["integrations"]} />);
    expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
  });
});
