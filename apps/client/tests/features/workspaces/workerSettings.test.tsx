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
import { holdFirst } from "../../support/reads";
import { openPanels, openSettings } from "../../support/settings";
import { PROJECT, proposalQuestion, proposalRow } from "../../support/workerTuning";

jest.setTimeout(20_000);
jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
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
  expect(group().getByTestId("worker-setting-memory")).toHaveTextContent("Memory limit4 GiBFrom the administrator's template · Allowed: 1 GiB to 8 GiB");
  expect(group().getByTestId("worker-setting-memory_request")).toHaveTextContent("Memory request4 GiBThe same as the limit · Allowed: 1 GiB to 8 GiB");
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

it("shows the script by its length, how it ran last, and each whole text when asked", async () => {
  await opened([], [
    { setting: "startup_script", value: "set -e\napt-get install -y jq\n", source: "project", script: { result: "failed", exit_code: 100, duration_ms: 2500, tail: "E: no such package" } },
    { setting: "instructions", value: "Run the tests.", source: "cluster" },
  ]);
  const script = within(group().getByTestId("worker-setting-startup_script"));
  expect(script.getByText("Start-up script")).toBeTruthy();
  expect(script.getByText("2 lines")).toBeTruthy();
  expect(script.getByText("Last run, in the newest worker that has it: failed with exit code 100 after 2.5 seconds")).toBeTruthy();
  expect(script.queryByText(/no such package/)).toBeNull();
  await act(async () => void fireEvent.press(script.getByLabelText("End of its output")));
  expect(script.getByText("E: no such package")).toBeTruthy();
  await act(async () => void fireEvent.press(script.getByLabelText("Show the text: Start-up script")));
  expect(script.getByText(/apt-get install -y jq/)).toBeTruthy();
  expect(group().getByLabelText("Show the text: Extra instructions")).toBeTruthy();
});

it.each<[WorkerSettingRow["script"], string]>([
  [{ result: "ok", exit_code: 0, duration_ms: 1000, tail: "" }, "ended well after 1 second"],
  [{ result: "failed", duration_ms: 400, tail: "" }, "failed after 0.4 seconds"],
  [{ result: "timed_out", duration_ms: 600_000, tail: "" }, "stopped after 600 seconds, its longest time"],
])("says of a run %j", async (script, said) => {
  await opened([], [{ setting: "startup_script", value: "a", source: "project", script }]);
  expect(group().getByText(`Last run, in the newest worker that has it: ${said}`)).toBeTruthy();
  expect(group().queryByLabelText("End of its output")).toBeNull();
});

it("says that an addition is not in effect and why, and what a variable is", async () => {
  await opened([], [
    { setting: "skill:tests", value: "# Tests", source: "project", mark: "not_in_effect", because: "set by the repository github.com/acme-org/app" },
    { setting: "env:TOKEN_X", value: "none", source: "cluster", mark: "not_in_effect", because: "it holds what looks like a credential; a value that is stored and shown must hold none" },
    { setting: "env:GONE", value: "none", source: "cluster" },
    { setting: "env:MODE", value: "default", source: "project" },
    { setting: "startup_script", value: "unknown" },
  ]);
  expect(group().getByTestId("worker-setting-skill:tests")).toHaveTextContent(/^Skill tests1 lineNot in effect.*The project's value is not used: the repository github\.com\/acme-org\/app sets it itself/);
  expect(group().getByTestId("worker-setting-env:TOKEN_X")).toHaveTextContent(/^Variable TOKEN_XnoneNot in effect.*is not used: it holds what looks like a credential$/);
  expect(group().getByTestId("worker-setting-env:GONE")).toHaveTextContent(/^Variable GONEnone/);
  expect(group().getByTestId("worker-setting-env:MODE")).toHaveTextContent(/^Variable MODEdefaultConfirmed/);
  expect(group().getByTestId("worker-setting-startup_script")).toHaveTextContent("Start-up scriptcannot be read now");
  expect(group().queryByLabelText("Show the text: Start-up script")).toBeNull();
});

it("shows the texts of a change before and after it", async () => {
  await opened([change("c2", { setting: "instructions", old_value: "One.\nTwo.", new_value: "Three.", in_force: true }), change("c1", { setting: "instructions", old_value: null, new_value: "One.\nTwo." })]);
  const row = within(screen.getByTestId("worker-change-c2"));
  expect(row.getByText("Extra instructions: 2 lines → 1 line")).toBeTruthy();
  expect(row.queryByText("Three.")).toBeNull();
  await act(async () => void fireEvent.press(row.getByLabelText("Show the texts: Extra instructions: from 2 lines to 1 line")));
  expect(row.getByTestId("worker-change-old-c2")).toHaveTextContent(/One\..Two\./s);
  expect(row.getByTestId("worker-change-new-c2")).toHaveTextContent("Three.");
  const first = within(screen.getByTestId("worker-change-c1"));
  await act(async () => void fireEvent.press(first.getByLabelText(/^Show the texts/)));
  expect(first.queryByTestId("worker-change-old-c1")).toBeNull();
});

it("lists the changes with values, coordinator, user, reason and time, and a revert in the user's words", async () => {
  await opened([
    change("c2", { coordinator: null, old_value: "8Gi", new_value: null, reverts: "c1", reason: "Takes back the change from default to 8Gi.", by: "Ola", in_force: true }),
    change("c1", { coordinator: "coord-1" }),
    change("c0", { coordinator: "gone", new_value: "6Gi" }),
  ]);
  expect(ids()).toEqual(["worker-change-c2", "worker-change-c1", "worker-change-c0"]);
  const row = (id: string) => within(screen.getByTestId(`worker-change-${id}`));
  expect(row("c1").getByText("Memory limit: the administrator's default → 8 GiB")).toBeTruthy();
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
  expect(group().getByLabelText("Revert Memory limit: from the administrator's default to 8 GiB")).toHaveTextContent("Revert");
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

// #3110 FR-010, FR-014: the memory request beside the limit.
it("says that a request was cut to the memory limit, and lists its changes under its own name", async () => {
  await opened(
    [
      change("c2", { setting: "memory_request", old_value: "6Gi", new_value: null, reverts: "c1", coordinator: null, in_force: true }),
      change("c1", { setting: "memory_request", old_value: null, new_value: "6Gi" }),
    ],
    [
      { setting: "memory", value: "4Gi", source: "template" },
      { setting: "memory_request", value: "4Gi", source: "project", mark: "cut_to_memory_limit", allowed: { min: "1Gi", max: "12Gi" } },
    ],
  );
  const request = group().getByTestId("worker-setting-memory_request");
  expect(request).toHaveTextContent("Memory request4 GiBCut to the memory limitConfirmed for this project · Allowed: 1 GiB to 12 GiB");
  expect(within(request).getByText("Cut to the memory limit")).toBeTruthy();
  expect(group().getByText("Memory request: none of its own → 6 GiB")).toBeTruthy();
  expect(group().getByLabelText("Revert Memory request: from 6 GiB to none of its own")).toBeTruthy();
});

// #3109 (FR-007, FR-008).
it("announces that it loads, sends one request however often it is left, and asks again after a failure when it is opened again", async () => {
  const mock = createMockApi();
  const read = holdFirst(mock, "workerSettings");
  const { show } = await openPanels("projects", mock);
  const asked = read.calls();
  const reopen = async () => {
    await show("account");
    await show("projects");
  };
  expect(group().getByTestId("worker-settings-loading")).toBe(group().getByRole("progressbar", { name: en["workerSettings.loading"] }));
  await reopen();
  expect(read.calls()).toBe(asked);
  await read.fail();
  expect(group().getByTestId("worker-settings-failed")).toBeTruthy();
  await reopen();
  expect(read.calls()).toBe(asked + 1);
  expect(group().queryByTestId("worker-settings-failed")).toBeNull();
  expect(group().getByTestId("worker-setting-memory")).toBeTruthy();
  await reopen();
  expect(read.calls()).toBe(asked + 1);
});
