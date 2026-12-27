// #1957 M5 (US1): Settings > Daemons > Provisioned daemons: the add and edit form with its checks and
// refusals, a start's steps and failure, the stop and removal confirmations, the leftovers after a
// removal, the read-only view for a non-owner and the states of an orchestrator that offers no kind.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react-native";
import { ApiError, type KindSettings } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, value: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), value));

const settings: KindSettings = { kind: "kubernetes", image: "registry.example/daemon:1", cpu_milli: 1000, memory_bytes: 1024 * 1024 * 1024, storage_size: "1Gi", allowed_secrets: [] };

async function withDaemon(mock = createMockApi()) {
  await mock.api.orchestrator.addProvisionedDaemon("build box", settings);
  await openSettings(mock);
  return mock;
}

async function fillForm(over: Record<string, string> = {}) {
  const values: Record<string, string> = { Name: "box", Image: "img:1", "CPU (millicores)": "500", "Memory (MiB)": "256", "Storage size": "1Gi", ...over };
  for (const [label, value] of Object.entries(values)) if (!(label === "Name" && screen.queryByTestId("edit-daemon-note"))) await type(label, value);
}

describe("provisioned daemons (#1957 M5)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("adds a daemon through the form and lists it stopped; the form checks its fields and names a taken name", async () => {
    const mock = await openSettings();
    expect(screen.getByText("No provisioned daemons yet.")).toBeTruthy();
    await press(screen.getByRole("button", { name: "Add provisioned daemon" }));
    await press(screen.getByRole("button", { name: "Add daemon" }));
    expect(screen.getByTestId("add-daemon-error-name")).toHaveTextContent("Fill this in.");
    expect(screen.getByTestId("add-daemon-error-cpu")).toHaveTextContent("Enter a whole number above zero.");
    await fillForm({ "Allowed secrets": "bogus" });
    await press(screen.getByRole("button", { name: "Add daemon" }));
    expect(screen.getByText("Use sign_in:CLI or registry_pull:NAME on each line.")).toBeTruthy();
    await fillForm({ "Storage class": "fast", "Project repository": "https://github.com/acme/app.git", "Allowed secrets": "sign_in:claude\nregistry_pull:pull" });
    await press(screen.getByRole("button", { name: "Add daemon" }));
    await waitFor(() => expect(screen.queryByTestId("add-daemon-dialog")).toBeNull());
    expect(screen.getByTestId("provisioned-state-pv1")).toHaveTextContent("Stopped");
    expect(await mock.api.orchestrator.listProvisionedDaemons()).toHaveLength(1);
    await press(screen.getByRole("button", { name: "Add provisioned daemon" }));
    await fillForm({ Name: "box" });
    await press(screen.getByRole("button", { name: "Add daemon" }));
    expect(await screen.findByTestId("add-daemon-error-name")).toHaveTextContent("This name is already in use.");
    await press(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId("add-daemon-dialog")).toBeNull();
  });

  it("shows the orchestrator's refusal of a field beside the field", async () => {
    const mock = await openSettings();
    jest.spyOn(mock.api.orchestrator, "addProvisionedDaemon").mockResolvedValue({ outcome: "invalid_settings", fields: [{ field: "image", reason: "empty" }, { field: "other", reason: "odd" }] });
    await press(screen.getByRole("button", { name: "Add provisioned daemon" }));
    await fillForm();
    await press(screen.getByRole("button", { name: "Add daemon" }));
    expect(await screen.findByText("The orchestrator refused this value: empty")).toBeTruthy();
    expect(screen.getByTestId("add-daemon-error-name")).toHaveTextContent("The orchestrator refused this value: odd");
  });

  it("edits a stopped daemon with its name fixed and the note that the saved settings are not shown", async () => {
    const mock = await withDaemon();
    const edit = jest.spyOn(mock.api.orchestrator, "editProvisionedDaemon");
    await press(screen.getByRole("button", { name: "Edit build box" }));
    expect(screen.getByTestId("edit-daemon-note")).toBeTruthy();
    expect(screen.getByLabelText("Name")).toBeDisabled();
    await fillForm();
    await press(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(screen.queryByTestId("add-daemon-dialog")).toBeNull());
    expect(edit).toHaveBeenCalledWith("pv1", expect.objectContaining({ image: "img:1", cpu_milli: 500 }));
  });

  it("walks a start's steps and ends running, then stops", async () => {
    const mock = await withDaemon();
    mock.control.holdProvisionSteps(true);
    await press(screen.getByRole("button", { name: "Start build box" }));
    await waitFor(() => expect(screen.getByTestId("provisioned-state-pv1")).toHaveTextContent("Starting"));
    expect(screen.getByTestId("step-progress")).toBeTruthy();
    for (let i = 0; i < 6; i++) await act(async () => mock.control.advanceProvisionStep());
    await waitFor(() => expect(screen.getByTestId("provisioned-state-pv1")).toHaveTextContent("Running"));
    expect(screen.queryByTestId("step-progress")).toBeNull();
    await press(screen.getByRole("button", { name: "Stop build box" }));
    await waitFor(() => expect(screen.getByTestId("provisioned-state-pv1")).toHaveTextContent("Stopped"));
  }, 20_000);

  it("shows the step and the cause of a failed start, and a refused start", async () => {
    const mock = await withDaemon();
    mock.control.setProvisionStepMs(20);
    mock.control.failProvisionStart({ step: "create_pod", cause: "quota exceeded" });
    await press(screen.getByRole("button", { name: "Start build box" }));
    expect(await screen.findByTestId("provisioned-failure-pv1")).toHaveTextContent('Failed at "Create the pod": quota exceeded. quota exceeded');
    expect(screen.getByTestId("provisioned-state-pv1")).toHaveTextContent("Failed");
    jest.spyOn(mock.api.orchestrator, "startProvisionedDaemon").mockRejectedValue(new ApiError("refused", "already_starting"));
    await press(screen.getByRole("button", { name: "Start build box" }));
    expect(await screen.findByText("It is already starting.")).toBeTruthy();
  });

  it("asks before a stop that ends sessions, and stops once confirmed", async () => {
    const mock = await withDaemon();
    mock.control.holdProvisionSteps(true);
    mock.control.setProvisionedSessions("pv1", ["s1", "s2"]);
    await press(screen.getByRole("button", { name: "Start build box" }));
    await waitFor(() => expect(screen.getByTestId("provisioned-state-pv1")).toHaveTextContent("Starting"));
    await press(screen.getByRole("button", { name: "Stop build box" }));
    const confirm = within(await screen.findByTestId("provisioned-stop-confirm"));
    expect(confirm.getByText(/ends these sessions: s1, s2/)).toBeTruthy();
    await press(confirm.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId("provisioned-stop-confirm")).toBeNull();
    await press(screen.getByRole("button", { name: "Stop build box" }));
    await press(within(await screen.findByTestId("provisioned-stop-confirm")).getByRole("button", { name: "Stop daemon" }));
    await waitFor(() => expect(screen.getByTestId("provisioned-state-pv1")).toHaveTextContent("Stopped"));
  });

  it("removes a daemon after a confirmation and keeps what the removal left behind after the row is gone", async () => {
    const mock = await withDaemon();
    mock.control.setProvisionedLeftovers(["volume pv-build-box"]);
    await press(screen.getByRole("button", { name: "More actions for build box" }));
    await press(await screen.findByTestId("remove"));
    const confirm = within(await screen.findByTestId("provisioned-remove-confirm"));
    await press(confirm.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId("provisioned-remove-confirm")).toBeNull();
    await press(screen.getByRole("button", { name: "More actions for build box" }));
    await press(await screen.findByTestId("remove"));
    await press(within(await screen.findByTestId("provisioned-remove-confirm")).getByRole("button", { name: "Remove daemon" }));
    await waitFor(() => expect(screen.queryByTestId("provisioned-row-pv1")).toBeNull());
    expect(screen.getByTestId("provisioned-leftovers")).toHaveTextContent("build box was removed, but could not clean up: volume pv-build-box.");
  });

  it("offers a replace for a version mismatch and a read-only list to anyone but an owner", async () => {
    const mock = await withDaemon();
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "provisioned", value: { id: "pv1", name: "build box", kind: "kubernetes", desired: "running", state: "version_mismatch", daemon_version: "1.0", supported_versions: ["2.0"] } } }));
    expect(screen.getByText("The daemon runs version 1.0; this orchestrator supports 2.0.")).toBeTruthy();
    const replace = jest.spyOn(mock.api.orchestrator, "replaceProvisionedDaemon");
    await press(screen.getByRole("button", { name: "Replace build box" }));
    expect(replace).toHaveBeenCalledWith("pv1");
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByRole("button", { name: "Replace build box" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Add provisioned daemon" })).toBeNull();
    expect(screen.getByText("build box")).toBeTruthy();
  });

  it("names the coordinator of a worker's daemon and refuses its removal in words (#2915, US6.4)", async () => {
    const mock = await withDaemon();
    const value = { id: "pv1", name: "worker a1", kind: "kubernetes" as const, desired: "running", state: "running", role: "worker" as const, coordinator: { id: "c1", name: "api", state: "running" } };
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "provisioned", value } }));
    expect(screen.getByTestId("provisioned-coordinator-pv1")).toHaveTextContent("Daemon of a worker of coordinator api. Closing the worker releases it.");
    expect(screen.queryByLabelText("Stop worker a1")).toBeNull();
    jest.spyOn(mock.api.orchestrator, "removeProvisionedDaemon").mockRejectedValueOnce(new ApiError("refused", "worker_daemon"));
    await press(screen.getByLabelText("More actions for worker a1"));
    await press(await screen.findByTestId("remove"));
    expect(await screen.findByText("This daemon belongs to a coordinator's worker. Closing the worker releases it.")).toBeTruthy();
  });

  it("shows what is unsaved before a daemon of no worker is removed (#2915, FR-021)", async () => {
    const mock = await withDaemon();
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "provisioned", value: { id: "pv1", name: "worker a1", kind: "kubernetes", desired: "running", state: "running", role: "worker" } } }));
    const unsaved = { read: "read" as const, repositories: [{ label: "app", files: [{ path: "draft.md", state: "untracked" as const }], files_total: 1, commits: [], commits_total: 0, stashes: [], stashes_total: 0 }] };
    const remove = jest.spyOn(mock.api.orchestrator, "removeProvisionedDaemon").mockResolvedValue({ outcome: "confirmation_required", willDelete: ["volume"], unsaved });
    await press(screen.getByLabelText("More actions for worker a1"));
    await press(await screen.findByTestId("remove"));
    expect(await screen.findByTestId("provisioned-remove-unsaved")).toHaveTextContent(/1 file.*New file draft\.md/);
    remove.mockResolvedValue({ outcome: "removed", leftovers: [] });
    await press(screen.getByTestId("provisioned-remove-confirm-confirm"));
    expect(remove).toHaveBeenLastCalledWith("pv1", true);
  });

  it("shows a coordinator's dedicated daemon with the coordinator's state and cause, and no owner action (#2460, FR-015)", async () => {
    const mock = await withDaemon();
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "provisioned", value: { id: "pv1", name: "build box", kind: "kubernetes", desired: "stopped", state: "failed", failure: { step: "await_link", cause: "link_timeout", reason: "no link", elapsed_ms: 1 }, coordinator: { id: "c1", name: "api", state: "failed", cause: "coordinator.pod.not_enrolled" } } } }));
    expect(screen.getByTestId("provisioned-coordinator-pv1")).toHaveTextContent("Dedicated daemon of coordinator api: failed. Its daemon did not enrol in time. Once the coordinator is removed, you can stop or remove this daemon.");
    expect(screen.queryByRole("button", { name: "Start build box" })).toBeNull();
    expect(screen.queryByLabelText("Edit build box")).toBeNull();
    expect(screen.queryByLabelText("More actions for build box")).toBeNull();
  });

  it("says so when the orchestrator offers no kind", async () => {
    const none = createMockApi();
    none.control.setProvisionerKinds([{ kind: "kubernetes", offered: false, reason: "no cluster" }]);
    await openSettings(none);
    expect(await screen.findByTestId("provisioned-unavailable")).toHaveTextContent("This orchestrator does not offer provisioned daemons: no cluster");
  });

  it("treats unknown_type as no kind and shows another failure", async () => {
    const old = createMockApi();
    jest.spyOn(old.api.orchestrator, "listProvisioners").mockRejectedValue(new ApiError("unknown_type"));
    await openSettings(old);
    expect(await screen.findByTestId("provisioned-unavailable")).toHaveTextContent("This orchestrator does not offer provisioned daemons.");
  });

  it("names a read that failed", async () => {
    const broken = createMockApi();
    jest.spyOn(broken.api.orchestrator, "listProvisioners").mockRejectedValue(new ApiError("forbidden"));
    await openSettings(broken);
    expect(await screen.findByText(/Could not read the provisioned daemons/)).toBeTruthy();
  });

  it("keeps a row whose kind is no longer offered from starting", async () => {
    const mock = await withDaemon();
    await act(async () => mock.control.setProvisionerKinds([{ kind: "kubernetes", offered: false, reason: "no cluster" }]));
    await openSettings(mock);
    expect(screen.getAllByRole("button", { name: "Start build box" })[0]).toBeDisabled();
  });
});
