// #2996 M9 (FR-031, FR-032, FR-034): the worker settings of a project beside its other groups: the values in
// force with where they come from, and every change, the newest first, reverted in place.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type RevertOutcome, type WorkerChangeRow, type WorkerSettingRow } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import en from "../../../src/i18n/en.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { ViewerProjectRepositories } from "../../../src/features/workspaces/OrchestratorProjects";
import { renderWithApi } from "../../support/renderWithApi";
import { openSettings } from "../../support/settings";
import { PROJECT, proposalQuestion, proposalRow } from "../../support/workerTuning";

jest.setTimeout(20_000);
beforeEach(() => localeStore.getState().setLocale("en"));

const change = (id: string, over: Partial<WorkerChangeRow> = {}): WorkerChangeRow => ({ id, setting: "memory", old_value: null, new_value: "8Gi", coordinator: "coord-1", by: "Ann", reason: "The build was killed.", at: 60, in_force: false, ...over });
const group = () => within(screen.getByTestId(`project-group-workers-${PROJECT}`));
const press = (testID: string) => act(async () => void fireEvent.press(screen.getByTestId(testID)));
const ids = () => group().queryAllByTestId(/^worker-change-c\d+$/).map((n) => n.props.testID as string);

async function opened(changes: WorkerChangeRow[] = [], settings?: WorkerSettingRow[]) {
  const mock = createMockApi();
  await mock.api.orchestrator.createCoordinator("alpha", [PROJECT]);
  mock.control.setWorkerSettings(PROJECT, { changes, ...(settings ? { settings } : {}) });
  await openSettings(mock);
  return mock;
}

it("shows each value with its source and limits, and says that nothing was changed", async () => {
  await opened();
  expect(group().getByTestId("worker-setting-memory")).toHaveTextContent("Memory4 GiBFrom the administrator's template · Allowed: 1 GiB to 8 GiB");
  expect(group().getByTestId("worker-setting-cpu")).toHaveTextContent("CPU2 CPUsFrom the administrator's template · Allowed: 0.5 CPUs to 4 CPUs");
  expect(group().getByTestId("worker-setting-model")).toHaveTextContent("Modelthe default of the AI CLIFrom the AI CLI");
  expect(group().getByTestId("worker-changes-empty")).toHaveTextContent(en["workerSettings.changes.empty"]);
});

it("says every mark in words, and why a value is not used", async () => {
  await opened([], [
    { setting: "memory", value: "8Gi", source: "project", mark: "cut_to_limit" },
    { setting: "cpu", value: "6", source: "project", mark: "above_limit" },
    { setting: "model", value: "default", source: "cluster", mark: "not_in_effect", because: "the value is no name" },
    { setting: "effort", value: "unknown" },
  ]);
  expect(group().getByTestId("worker-setting-memory")).toHaveTextContent(/Cut to the limit/);
  expect(group().getByTestId("worker-setting-cpu")).toHaveTextContent(/Above the limit/);
  expect(group().getByTestId("worker-setting-model")).toHaveTextContent(/Not in effect.*The project's value is not used: the value is no name/);
  expect(group().getByTestId("worker-setting-effort")).toHaveTextContent("Effortcannot be read now");
});

it("lists the changes with values, coordinator, user, reason and time, and a revert in the user's words", async () => {
  await opened([
    change("c2", { coordinator: null, old_value: "8Gi", new_value: null, reverts: "c1", reason: "Takes back the change from default to 8Gi.", by: "Ola", in_force: true }),
    change("c1", { coordinator: "coord-1" }),
    change("c0", { coordinator: "gone", new_value: "6Gi" }),
  ]);
  expect(ids()).toEqual(["worker-change-c2", "worker-change-c1", "worker-change-c0"]);
  const row = (id: string) => within(screen.getByTestId(`worker-change-${id}`));
  expect(row("c1").getByText("Memory: the administrator's default → 8 GiB")).toBeTruthy();
  expect(row("c1").getByText("Proposed by alpha, confirmed by Ann")).toBeTruthy();
  expect(row("c1").getByText("The build was killed.")).toBeTruthy();
  expect(row("c1").getByTestId("worker-change-time-c1")).toBeTruthy();
  expect(row("c0").getByText("Proposed by a removed coordinator, confirmed by Ann")).toBeTruthy();
  expect(row("c2").getByText("Reverted by Ola")).toBeTruthy();
  expect(row("c2").queryByText(/Takes back/)).toBeNull();
  expect(row("c2").getByText("In force")).toBeTruthy();
  expect(screen.queryByTestId("worker-revert-c1")).toBeNull();
});

it("reverts a change in one press, with no dialog; the list shows it", async () => {
  await opened([change("c1", { in_force: true })], [{ setting: "memory", value: "8Gi", source: "project" }]);
  expect(group().getByLabelText("Revert Memory: from the administrator's default to 8 GiB")).toHaveTextContent("Revert");
  await press("worker-revert-c1");
  expect(screen.getByTestId("worker-revert-outcome")).toHaveTextContent(en["workerSettings.revert.done"]);
  expect(group().getAllByText("Reverted by you")).toHaveLength(1);
  expect(screen.queryByTestId("worker-revert-c1")).toBeNull();
});

it.each<[RevertOutcome, string]>([
  [{ outcome: "not_in_force" }, "Its value is no longer in force. Nothing was changed."],
  [{ outcome: "not_written", why: "the cluster refused it" }, "Not stored: the cluster refused it. You can try again."],
  [{ outcome: "settling" }, "A change of this setting was still being stored. If this change stays in force, you can revert it again."],
])("says what a revert came to: %j", async (outcome, said) => {
  const mock = await opened([change("c1", { in_force: true })]);
  jest.spyOn(mock.api.orchestrator, "revertWorkerChange").mockResolvedValueOnce(outcome);
  await press("worker-revert-c1");
  expect(screen.getByTestId("worker-revert-outcome")).toHaveTextContent(said);
});

it("an unclear revert is told until the settings are read again", async () => {
  const changes = [change("c1", { in_force: true })];
  const mock = await opened(changes);
  jest.spyOn(mock.api.orchestrator, "revertWorkerChange").mockResolvedValueOnce({ outcome: "settling" });
  await press("worker-revert-c1");
  expect(screen.getByTestId("worker-revert-outcome")).toBeTruthy();
  expect(screen.getByTestId("worker-revert-c1")).toBeEnabled();
  await act(async () => mock.control.setWorkerSettings(PROJECT, { changes }));
  expect(screen.queryByTestId("worker-revert-outcome")).toBeNull();
});

it("has no revert once it was taken, before the list is read again", async () => {
  const mock = await opened([change("c1", { in_force: true }), change("c0", { setting: "cpu", new_value: "3", in_force: true })]);
  jest.spyOn(mock.api.orchestrator, "revertWorkerChange").mockResolvedValueOnce({ outcome: "reverted" });
  jest.spyOn(mock.api.orchestrator, "workerSettings").mockImplementationOnce(() => new Promise(() => {}));
  await press("worker-revert-c1");
  expect(screen.getByTestId("worker-revert-outcome")).toHaveTextContent(en["workerSettings.revert.done"]);
  expect(screen.queryByTestId("worker-revert-c1")).toBeNull();
  expect(screen.getByTestId("worker-revert-c0")).toBeEnabled();
});

it("a refused revert says why at its place", async () => {
  const mock = await opened([change("c1", { in_force: true })]);
  jest.spyOn(mock.api.orchestrator, "revertWorkerChange").mockRejectedValueOnce(new ApiError("timeout"));
  await press("worker-revert-c1");
  expect(screen.getByTestId("worker-revert-failure")).toHaveTextContent(en["error.timeout"]);
});

it("follows a change made elsewhere without a reload, and counts the open proposals", async () => {
  const mock = await opened();
  await act(async () => mock.control.setWorkerSettings(PROJECT, { changes: [change("c1", { in_force: true })] }));
  expect(ids()).toEqual(["worker-change-c1"]);
  await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "question", value: proposalQuestion(proposalRow("coord-1", "p1")) } }));
  expect(group().getByTestId("worker-proposals-open")).toHaveTextContent("1 proposal waits for an answer in the coordinator's chat.");
});

it("shows older changes when asked, and keeps them over an update", async () => {
  const many = Array.from({ length: 60 }, (_, i) => change(`c${100 - i}`));
  const mock = await opened(many);
  expect(ids()).toHaveLength(50);
  await press("worker-changes-older");
  expect(ids()).toHaveLength(60);
  expect(screen.queryByTestId("worker-changes-older")).toBeNull();
  await act(async () => mock.control.setWorkerSettings(PROJECT, { changes: [change("c101", { in_force: true }), ...many] }));
  expect(ids()).toHaveLength(61);
});

it("shows that it loads, then a failure with a way to try again", async () => {
  const mock = createMockApi();
  let fail!: (e: Error) => void;
  jest.spyOn(mock.api.orchestrator, "workerSettings").mockImplementationOnce(() => new Promise((_, reject) => (fail = reject)));
  await openSettings(mock);
  expect(group().getByTestId("worker-settings-loading")).toBeTruthy();
  await act(async () => fail(new ApiError("timeout")));
  expect(group().getByTestId("worker-settings-failed")).toHaveTextContent(/The worker settings could not be read:/);
  await press("worker-settings-retry");
  expect(group().getByTestId("worker-setting-memory")).toBeTruthy();
  expect(group().queryByTestId("worker-settings-failed")).toBeNull();
});

it("a viewer reads the values and the changes, with no revert", async () => {
  const mock = createMockApi();
  mock.control.setWorkerSettings(PROJECT, { changes: [change("c1", { in_force: true })] });
  mock.control.setRole("viewer");
  await renderWithApi(
    <SnapshotProvider>
      <ViewerProjectRepositories />
    </SnapshotProvider>,
    mock,
  ).view;
  await act(async () => {});
  expect(group().getByTestId("worker-setting-memory")).toBeTruthy();
  expect(ids()).toEqual(["worker-change-c1"]);
  expect(screen.queryByTestId("worker-revert-c1")).toBeNull();
});
