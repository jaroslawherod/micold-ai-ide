// #2915 US6 (T044, T045): where a worker with a pod of its own stands, on the board and in the children;
// a kept pod's unsaved work, discarded or saved; the removal that asks before work is lost.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type ChildRow, type TaskRow, type UnsavedWork, type WorkerLoss, type WorkerPodView } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { UnsavedWorkList } from "../../../src/ui/UnsavedWorkList";
import { isFinished, sortChildren } from "../../../src/features/coordination/child";
import { COORDINATOR_CAUSES, coordinatorCauseKey } from "../../../src/features/coordination/coordinatorCauseKey";
import { Desk } from "../../../src/features/coordination/desk/Desk";
import { loadPage } from "../../support/mockRouter";
import { coordinatorTabKey, type CoordinatorTab } from "../../../src/features/coordination/useCoordinatorTab";
import { podCauseKey } from "../../../src/features/coordination/worker";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import en from "../../../src/i18n/en.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1280, height: 900, scale: 1, fontScale: 1 }) }));

const PROJECT = "remote:github.com/acme-org/app";
const UNSAVED: UnsavedWork = {
  read: "read",
  repositories: [
    {
      label: "app",
      files: [
        { path: "src/a.rs", state: "changed" },
        { path: "notes.md", state: "untracked" },
      ],
      files_total: 5,
      commits: [{ short_hash: "abc1234", subject: "wip" }],
      commits_total: 1,
      stashes: ["On x: later"],
      stashes_total: 1,
    },
  ],
};
const KEPT: WorkerPodView = { state: "kept", unsaved: UNSAVED, can_discard: true };

/** Its pod was given back three hours ago (#2968). */
const HOURS = (n: number) => Math.floor(Date.now() / 1000) - n * 3600;
const WITHOUT: WorkerPodView = { ...KEPT, without_pod: { since: HOURS(3), last_active: HOURS(4), checked_at: HOURS(3) } };

const AWAY: WorkerPodView = { state: "unreachable", cause: "worker.pod.unreachable", can_discard: true };

const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));

async function mounted(tab: CoordinatorTab) {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
  window.localStorage.setItem(coordinatorTabKey(id), tab);
  loadPage({ id }, "/coordinator");
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Desk />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const child = (unit: string, pod?: WorkerPodView, over: Partial<ChildRow> = {}): ChildRow => ({ unit, coordinator: id, project: PROJECT, workspace: ["app"], state: "working", last_activity: 1, prs: [], ready_to_close: false, ...(pod ? { pod } : {}), ...over });
  const task = (key: string, over: Partial<TaskRow> = {}): TaskRow => ({ id: key, coordinator: id, title: `Task ${key}`, project: PROJECT, phase: "plan", phase_since: 1, holds_slot: true, position: 0, ...over });
  const push = (...values: ({ type: "child"; value: ChildRow } | { type: "task"; value: TaskRow })[]) =>
    act(async () => mock.control.pushBatch(values.map((entity) => ({ kind: "upsert" as const, entity }))));
  return { mock, id, child, task, push };
}

const loss = (unit: string, over: Partial<WorkerLoss> = {}): WorkerLoss => ({ unit, project: PROJECT, branch: `task-${unit}`, in_turn: false, digest: "d1", unsaved: UNSAVED, ...over });

const SIZE = { memory: "2Gi", memory_request: "2Gi", cpu: "2", cpu_request: "2" };
const LARGER = { ...SIZE, memory: "4Gi", memory_request: "4Gi" };
/** It waits for room for a larger pod and may go on at its last size (#3079). */
const waiting = (over: Partial<NonNullable<WorkerPodView["last_size"]>> = {}): WorkerPodView => ({ ...AWAY, cause: "worker.pod.waiting_for_room", last_size: { stage: "waits", size: SIZE, waits_for: LARGER, can_choose: true, ...over } });

describe("a worker's pod (#2915)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("says on the board that a worker starts, which attempt it is and what it waits for", async () => {
    const { task, push } = await mounted("kanban");
    await push({ type: "task", value: task("a", { pod: { state: "starting" } }) });
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("Its worker is starting", { exact: false });
    await push({ type: "task", value: task("a", { pod: { state: "starting", attempt: 2, cause: "worker.pod.no_node", cause_detail: "0/3 nodes" } }) });
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("Its worker is starting, attempt 2: no node of the cluster has room for its pod (0/3 nodes)", { exact: false });
    await push({ type: "task", value: task("a", { pod: { state: "running" } }) });
    expect(screen.queryByTestId("task-pod-a")).toBeNull();
  });

  it("says in TODO why the last start made no worker", async () => {
    const { task, push } = await mounted("kanban");
    await push(
      { type: "task", value: task("a", { phase: "todo", start_cause: { no_room: true, cause: "worker.pod.quota" } }) },
      { type: "task", value: task("b", { phase: "todo", position: 1, start_cause: { no_room: false, cause: "worker.pod.storage" } }) },
    );
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("Not started, there was no room: the quota of the cluster is used up", { exact: false });
    expect(screen.getByTestId("task-pod-b")).toHaveTextContent("Not started: its pod got no volume", { exact: false });
  });

  it("lists a kept pod's work, not among the finished, and discards what was shown", async () => {
    const { mock, child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", KEPT, { state: "done" }) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Closed with unsaved work", { exact: false });
    const list = screen.getByTestId("kept-unsaved-u1");
    expect(list).toHaveTextContent(/app: 5 files, 1 commit, 1 stash/);
    for (const name of ["Changed file src/a.rs", "New file notes.md", "Commit abc1234 wip", "Stash On x: later", "and 3 more"]) expect(within(list).getByText(name)).toBeTruthy();

    const discard = jest.spyOn(mock.api.orchestrator, "discardWorkerPod");
    discard.mockResolvedValueOnce({ outcome: "loss", workers: [loss("u1")] });
    await press(screen.getByTestId("kept-discard-u1"));
    expect(discard).toHaveBeenLastCalledWith("u1", "");
    expect(screen.getByTestId("discard-worker-dialog-body")).toHaveTextContent(/branch task-u1/);
    expect(screen.queryByTestId("discard-worker-dialog-notice")).toBeNull();
    // It changed meanwhile: asked again with the new list, and nothing is discarded unseen.
    discard.mockResolvedValueOnce({ outcome: "loss", workers: [loss("u1", { digest: "d2", unsaved: { read: "unknown", why: "offline", repositories: [] } })] });
    await press(screen.getByTestId("discard-worker-dialog-confirm"));
    expect(discard).toHaveBeenLastCalledWith("u1", "d1");
    expect(screen.getByTestId("discard-worker-dialog-notice")).toHaveTextContent(en["coordinator.worker.changed"]);
    expect(screen.getByTestId("unsaved-work")).toHaveTextContent(en["coordinator.worker.unsaved.offline"]);
    discard.mockResolvedValueOnce({ outcome: "discarded" });
    await press(screen.getByTestId("discard-worker-dialog-confirm"));
    expect(discard).toHaveBeenLastCalledWith("u1", "d2");
    expect(screen.queryByTestId("discard-worker-dialog")).toBeNull();
  });

  // #2968 FR-012: no word says that it has a pod or takes a place.
  it("shows a worker without a pod: since when, when it last worked, and what is unsaved", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", WITHOUT, { state: "done" }) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Closed: its files are kept and take no place", { exact: false });
    const times = screen.getByTestId("without-pod-u1");
    expect(times).toHaveTextContent(/Pod given back\s*3 hours ago/);
    // Said once, as the row's last activity, and not as a time of day: it can be days ago.
    expect(times).not.toHaveTextContent(/active/i);
    expect(screen.getByTestId("child-time-u1")).toHaveTextContent(/^4 hours ago$/);
    expect(times).toHaveTextContent(/Unsaved work read\s*3 hours ago/);
    expect(screen.getByTestId("kept-unsaved-u1")).toHaveTextContent(/notes\.md/);
    // Discard first, Start session last (R-BTN-2).
    const buttons = within(screen.getByTestId("kept-u1")).getAllByRole("button").map((b) => b.props.testID);
    expect(buttons).toEqual(["kept-discard-u1", "kept-start-u1"]);
    // What was unsaved could not be read: that is said, and it can be started or discarded all the same.
    await push({ type: "child", value: child("u1", { ...WITHOUT, unsaved: { read: "unknown", why: "offline", repositories: [] } }) });
    expect(screen.getByTestId("kept-unsaved-u1")).toHaveTextContent(en["coordinator.worker.unsaved.offline"]);
    expect(screen.getByTestId("kept-start-u1")).toBeTruthy();
  });

  it("leaves out what is not known of a worker without a pod", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", { ...KEPT, without_pod: { since: HOURS(3) } }) });
    const times = screen.getByTestId("without-pod-u1");
    expect(times).toHaveTextContent(/3 hours ago/);
    expect(times).not.toHaveTextContent(/read/);
    expect(screen.getByTestId("child-time-u1")).toHaveTextContent(/\d/);
    expect(screen.getByTestId("child-time-u1")).not.toHaveTextContent(/ago/);
  });

  it("says how far a worker is that comes back, with nothing to click but Discard", async () => {
    const { child, push } = await mounted("children");
    const back = (coming_back: "waiting_for_room" | "starting", over: Partial<WorkerPodView> = {}) => ({ ...WITHOUT, ...over, without_pod: { ...WITHOUT.without_pod!, coming_back } });
    await push({ type: "child", value: child("u1", back("waiting_for_room")) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Waits for room, then its session starts", { exact: false });
    expect(screen.queryByTestId("kept-start-u1")).toBeNull();
    expect(screen.getByTestId("kept-discard-u1")).toBeTruthy();
    await push({ type: "child", value: child("u1", back("waiting_for_room", { cause: "worker.pod.no_node" })) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Waits for room, then its session starts: no node of the cluster has room for its pod", { exact: false });
    await push({ type: "child", value: child("u1", back("starting")) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Its pod comes back, then its session starts", { exact: false });
    expect(screen.queryByTestId("kept-start-u1")).toBeNull();
  });

  it("says why a worker did not come back, and offers its session again", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", { ...WITHOUT, cause: "worker.pod.revoked" }) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Closed: its files are kept and take no place. It did not come back: its daemon was revoked", { exact: false });
    expect(screen.getByTestId("kept-start-u1")).toBeTruthy();
    // Asked again, it comes back and the old cause is gone.
    await press(screen.getByTestId("kept-start-u1"));
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Its pod comes back, then its session starts", { exact: false });
    expect(screen.getByTestId("child-pod-u1")).not.toHaveTextContent("revoked", { exact: false });
  });

  // #2968 US2: the worker of an open task, which is held, paused or waits for its checks.
  it("shows the worker of an open task without a pod in the user's group, with its session to start and nothing to discard", async () => {
    const { mock, child, task, push } = await mounted("children");
    const rests: WorkerPodView = { ...WITHOUT, state: "running", can_discard: false };
    await push(
      { type: "task", value: task("a", { unit: "u1", phase: "ci" }) },
      { type: "task", value: task("b", { unit: "u3", hold: { by: { kind: "coordinator" }, since: 1 } }) },
      { type: "child", value: child("u1", rests) },
      { type: "child", value: child("u2", undefined, { last_activity: 99 }) },
      { type: "child", value: child("u3", rests) },
    );
    expect(screen.getAllByTestId(/^child-line-/).map((e) => e.props.testID)).toEqual(["child-line-u1", "child-line-u3", "child-line-u2"]);
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent(/(?<!Closed: )its files are kept and take no place$/i);
    expect(screen.getByTestId("kept-unsaved-u1")).toHaveTextContent(/notes\.md/);
    expect(screen.queryByTestId("kept-discard-u1")).toBeNull();
    // The server refuses the session of a held task until it is resumed.
    expect(screen.queryByTestId("kept-start-u3")).toBeNull();
    expect(screen.getByTestId("kept-held-u3")).toHaveTextContent(en["coordinator.worker.onHold"]);
    expect(screen.queryByTestId("kept-held-u1")).toBeNull();
    expect(screen.getByTestId("child-state-u3")).toHaveTextContent(en["child.state.onHold"]);
    expect(screen.getByTestId("child-state-u1")).toHaveTextContent(en["child.state.working"]);
    const start = jest.spyOn(mock.api.orchestrator, "startWorkerSession").mockResolvedValue(undefined as never);
    await press(screen.getByTestId("kept-start-u1"));
    expect(start).toHaveBeenCalledWith("u1");
  });

  it("leaves a task its own text on the board while its worker rests, and says once that it waits for room", async () => {
    const { task, push } = await mounted("kanban");
    const rests: WorkerPodView = { ...WITHOUT, state: "running", can_discard: false };
    const waits: WorkerPodView = { ...rests, without_pod: { ...rests.without_pod!, coming_back: "waiting_for_room" } };
    await push({ type: "task", value: task("a", { pod: rests, phase: "ci", waiting: { cause: "checks" } }) });
    expect(screen.getByTestId("task-wait-a")).toHaveTextContent("Waits for the checks", { exact: false });
    expect(screen.queryByTestId("task-pod-a")).toBeNull();
    await push({ type: "task", value: task("a", { pod: waits, waiting: { cause: "machine" } }) });
    expect(screen.getByTestId("task-wait-a")).toHaveTextContent("Paused: waits for room on its machine", { exact: false });
    expect(screen.queryByTestId("task-pod-a")).toBeNull();
    await push({ type: "task", value: task("a", { pod: { ...waits, cause: "worker.pod.no_node" }, waiting: { cause: "machine" } }) });
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("Waits for room, then its session starts: no node of the cluster has room for its pod", { exact: false });
    // A session that the user started waits for room while the task still waits for its checks.
    await push({ type: "task", value: task("a", { pod: waits, waiting: { cause: "checks" } }) });
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("Waits for room", { exact: false });
    // It did not come back: the board says why.
    await push({ type: "task", value: task("a", { pod: { ...rests, cause: "worker.pod.not_online" }, blocks: [{ cause: "worker_failed" }] }) });
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("It did not come back: its daemon did not come online in time", { exact: false });
  });

  it("says it in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", { ...WITHOUT, cause: "worker.pod.not_online" }) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Zamknięty: jego pliki są zachowane i nie zajmują miejsca. Nie wrócił: ", { exact: false });
    expect(screen.getByTestId("without-pod-u1")).toHaveTextContent(/Pod oddany/);
  });

  it("starts the session of a kept pod again, and shows a refusal", async () => {
    const { mock, child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", KEPT) });
    const start = jest.spyOn(mock.api.orchestrator, "startWorkerSession").mockRejectedValue(new ApiError("refused", "not_kept"));
    await press(screen.getByTestId("kept-start-u1"));
    expect(start).toHaveBeenCalledWith("u1");
    expect(screen.getByTestId("kept-failure-u1")).toHaveTextContent(en["refusal.coordinator.notKept"], { exact: false });
    // Above what it is about (R-STATE-3).
    const ids = within(screen.getByTestId("kept-u1")).getAllByTestId(/^kept-(failure|unsaved|start)-u1$/).map((e) => e.props.testID);
    expect(ids).toEqual(["kept-failure-u1", "kept-unsaved-u1", "kept-start-u1"]);
  });

  it("says that a worker cannot be reached, and lets the user discard it but not start its session", async () => {
    const { mock, child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", AWAY) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Its worker cannot be reached: its pod does not answer, its work is kept there", { exact: false });
    expect(screen.queryByTestId("kept-start-u1")).toBeNull();
    const discard = jest.spyOn(mock.api.orchestrator, "discardWorkerPod");
    discard.mockResolvedValueOnce({ outcome: "loss", workers: [loss("u1", { unsaved: { read: "unknown", why: "offline", repositories: [] } })] });
    await press(screen.getByTestId("kept-discard-u1"));
    expect(screen.getByTestId("unsaved-work")).toHaveTextContent(en["coordinator.worker.unsaved.offline"]);
    // It is back before the answer: the question goes with its reason.
    await push({ type: "child", value: child("u1", { state: "running" }) });
    expect(screen.queryByTestId("discard-worker-dialog")).toBeNull();
    expect(screen.queryByTestId("child-pod-u1")).toBeNull();
    await push({ type: "child", value: child("u1", { state: "releasing", cause: "worker.pod.lost" }, { state: "stopped" }) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Its pod is being removed: its work that was not pushed is lost", { exact: false });
  });

  it("marks the item of an unreachable worker", async () => {
    const { task, push } = await mounted("kanban");
    await push({ type: "task", value: task("a", { pod: AWAY, blocks: [{ cause: "unreachable" }] }) });
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("Its worker cannot be reached", { exact: false });
    expect(screen.getByTestId("task-a")).toHaveTextContent("its worker cannot be reached for now", { exact: false });
  });

  // #2996 FR-030: the pod is there to be discarded, but nothing says that it cannot be reached.
  it("says that a worker waits for room for a larger pod, and how large", async () => {
    const waits: WorkerPodView = { ...AWAY, cause: "worker.pod.waiting_for_room", cause_detail: "8Gi, 2 CPU" };
    const { task, push } = await mounted("kanban");
    await push({ type: "task", value: task("a", { pod: waits, blocks: [{ cause: "waiting_for_room", detail: "8Gi, 2 CPU" }] }) });
    const item = screen.getByTestId("task-a");
    expect(item).toHaveTextContent("Blocked: its worker waits for room for a larger pod (8Gi, 2 CPU)", { exact: false });
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("Its worker waits for room: its next pod is larger and finds none (8Gi, 2 CPU)", { exact: false });
    expect(item).not.toHaveTextContent("cannot be reached", { exact: false });
  });

  // #3080: its pod is up again, and its session could not be started in it.
  it("says why the session of a worker did not resume", async () => {
    const down: WorkerPodView = { state: "running", cause: "worker.pod.not_resumed", cause_detail: "no such session", can_discard: false };
    const { task, push } = await mounted("kanban");
    await push({ type: "task", value: task("a", { pod: down }) });
    expect(screen.getByTestId("task-pod-a")).toHaveTextContent("Its session did not resume: it could not be started in its new pod (no such session)", { exact: false });
  });

  it("offers a viewer nothing, and closes the dialog of one who becomes a viewer", async () => {
    const { mock, child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", KEPT) });
    await press(screen.getByTestId("kept-discard-u1"));
    expect(screen.getByTestId("discard-worker-dialog")).toBeTruthy();
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("discard-worker-dialog")).toBeNull();
    expect(screen.queryByTestId("kept-discard-u1")).toBeNull();
    expect(screen.queryByTestId("kept-start-u1")).toBeNull();
    expect(screen.getByTestId("kept-unsaved-u1")).toBeTruthy();
  });

  it("asks before a removal takes work, and again when another worker has some", async () => {
    const { mock, id } = await mounted("chat");
    const remove = jest.spyOn(mock.api.orchestrator, "removeCoordinator");
    remove.mockResolvedValueOnce({ outcome: "loss", workers: [loss("u1", { in_turn: true })] });
    await press(screen.getByTestId("desk-menu"));
    await press(screen.getByTestId("coordinator-remove"));
    await press(screen.getByTestId("coordinator-remove-dialog-confirm"));
    expect(remove).toHaveBeenLastCalledWith(id, undefined);
    expect(screen.getByTestId("coordinator-remove-dialog-body")).toHaveTextContent(/removes 1 worker with this work/);
    expect(screen.getByTestId("remove-loss-u1")).toHaveTextContent(/branch task-u1.*It is still working\./);
    remove.mockResolvedValueOnce({ outcome: "loss", workers: [loss("u1"), loss("u2")] });
    await press(screen.getByTestId("coordinator-remove-dialog-confirm"));
    expect(remove).toHaveBeenLastCalledWith(id, ["u1"]);
    expect(screen.getByTestId("coordinator-remove-dialog-notice")).toBeTruthy();
    remove.mockResolvedValueOnce({ outcome: "removed" });
    await press(screen.getByTestId("coordinator-remove-dialog-confirm"));
    expect(remove).toHaveBeenLastCalledWith(id, ["u1", "u2"]);
    expect(screen.queryByTestId("coordinator-remove-dialog")).toBeNull();
  });

  it("counts in Polish with its plural forms", async () => {
    localeStore.getState().setLocale("pl");
    const { view } = renderWithApi(<UnsavedWorkList work={UNSAVED} />, createMockApi());
    await view;
    expect(screen.getByTestId("unsaved-work")).toHaveTextContent(/app: 5 plików, 1 commit, 1 schowek/);
    expect(screen.getByText("i 3 kolejne")).toBeTruthy();
  });

  it("puts a kept child before the working ones", () => {
    const row = (unit: string, over: Partial<ChildRow>): ChildRow => ({ unit, coordinator: "c", project: PROJECT, workspace: [], state: "working", last_activity: 1, prs: [], ready_to_close: false, ...over });
    const kept = row("kept", { state: "done", pod: KEPT });
    expect(sortChildren([row("busy", { last_activity: 9 }), kept]).map((c) => c.unit)).toEqual(["kept", "busy"]);
    expect(isFinished(kept)).toBe(false);
    expect(sortChildren([row("busy", { last_activity: 9 }), row("away", { pod: AWAY })]).map((c) => c.unit)).toEqual(["away", "busy"]);
  });

  it("shows both sizes of a worker that waits for room, what going on does, and offers it (#3079)", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", waiting()) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Its worker waits for room for a pod of 4\u00a0GiB, 2 CPUs; its last one had 2\u00a0GiB, 2 CPUs", { exact: false });
    expect(screen.getByTestId("kept-last-size-u1")).toHaveTextContent("Going on starts it with its last size now; the larger size waits for its next pod.");
    const go = screen.getByTestId("kept-go-on-u1");
    expect(go).toHaveTextContent("Go on with 2\u00a0GiB, 2 CPUs");
    expect(go.props.accessibilityLabel).toMatch(/^Go on with 2\sGiB, 2 CPUs: the worker on .*app/);
    expect(screen.queryByTestId("kept-out-of-memory-u1")).toBeNull();
  });

  // A raised request alone waits too: the limits of both read the same.
  it("shows the requests when the limits of both sizes are the same (#3079)", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", waiting({ size: { ...LARGER, memory_request: "2Gi", cpu_request: "1" }, waits_for: LARGER })) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent(
      "a pod of 4\u00a0GiB, 2 CPUs (requests 4\u00a0GiB, 2 CPUs); its last one had 4\u00a0GiB, 2 CPUs (requests 2\u00a0GiB, 1 CPU)",
      { exact: false },
    );
    expect(screen.getByTestId("kept-go-on-u1")).toHaveTextContent("Go on with 4\u00a0GiB, 2 CPUs (requests 2\u00a0GiB, 1 CPU)");
  });

  it("says of a chosen worker that cannot be reached that it cannot (#3079)", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", { ...AWAY, last_size: { stage: "starting", size: SIZE } }) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Its worker cannot be reached", { exact: false });
  });

  it("says that it ran out of memory at its last size (#3079)", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", waiting({ out_of_memory: true })) });
    expect(screen.getByTestId("kept-out-of-memory-u1")).toHaveTextContent("It ran out of memory at 2\u00a0GiB, 2 CPUs.");
  });

  it("offers a viewer no choice, and none when the last size is not known (#3079)", async () => {
    const { mock, child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", waiting({ size: null, can_choose: false })) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Its worker waits for room for a pod of 4\u00a0GiB, 2 CPUs", { exact: false });
    expect(screen.getByTestId("kept-last-size-u1")).toHaveTextContent("Its last size is not known, so it cannot go on with it.");
    expect(screen.queryByTestId("kept-go-on-u1")).toBeNull();
    await push({ type: "child", value: child("u1", waiting()) });
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("kept-go-on-u1")).toBeNull();
    expect(screen.getByTestId("kept-last-size-u1")).toBeTruthy();
  });

  it("sends the choice once, busy while it is sent, and says that the worker starts with its last size (#3079)", async () => {
    const { mock, child, push } = await mounted("children");
    let answer = () => {};
    const send = jest.spyOn(mock.api.orchestrator, "continueAtLastSize").mockImplementation(() => new Promise<void>((resolve) => (answer = resolve)));
    await push({ type: "child", value: child("u1", waiting()) });
    await press(screen.getByTestId("kept-go-on-u1"));
    expect(screen.getByTestId("kept-go-on-u1").props.accessibilityState).toMatchObject({ disabled: true, busy: true });
    await press(screen.getByTestId("kept-go-on-u1"));
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith("u1");
    await act(async () => answer());
    await push({ type: "child", value: child("u1", { state: "running", last_size: { stage: "starting", size: SIZE } }) });
    expect(screen.getByTestId("child-pod-u1")).toHaveTextContent("Starts with its last size", { exact: false });
    expect(screen.queryByTestId("kept-go-on-u1")).toBeNull();
  });

  it.each([
    ["refused", new ApiError("refused", "has_room"), "There is room for the larger size now, so it starts with it."],
    ["failed", new ApiError("internal"), en["error.internal"]],
  ])("shows a choice that was %s in an error banner and keeps the button (#3079)", async (_how, error, said) => {
    const { mock, child, push } = await mounted("children");
    jest.spyOn(mock.api.orchestrator, "continueAtLastSize").mockRejectedValueOnce(error);
    await push({ type: "child", value: child("u1", waiting()) });
    await press(screen.getByTestId("kept-go-on-u1"));
    expect(screen.getByTestId("kept-choice-failure-u1")).toHaveTextContent(said, { exact: false });
    expect(screen.getByTestId("kept-go-on-u1")).toBeTruthy();
  });

  it("says that a choice was not stored, and keeps the button (#3079)", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", waiting({ not_stored: true })) });
    expect(screen.getByTestId("kept-choice-failure-u1")).toHaveTextContent("The last choice was not stored. Choose again.", { exact: false });
    expect(screen.getByTestId("kept-go-on-u1")).toBeTruthy();
  });

  it("announces politely that there was room after all (#3079)", async () => {
    const { child, push } = await mounted("children");
    await push({ type: "child", value: child("u1", { state: "running", last_size: { stage: "had_room", size: SIZE } }) });
    const mark = screen.getByTestId("child-pod-u1");
    expect(mark).toHaveTextContent("There was room for the larger size after all: it starts with it", { exact: false });
    let at = mark.parent;
    while (at && at.props.accessibilityLiveRegion === undefined) at = at.parent;
    expect(at?.props.accessibilityLiveRegion).toBe("polite");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("has words for every cause", () => {
    for (const cause of COORDINATOR_CAUSES) expect(en[coordinatorCauseKey(cause)]).toBeTruthy();
    expect(podCauseKey("worker.pod.of_tomorrow")).toBe("coordinator.worker.cause.unknown");
  });
});
