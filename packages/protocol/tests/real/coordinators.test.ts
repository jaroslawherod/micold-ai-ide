// #2778 M1 (T013): the real client's coordinator and repository requests, and the feed rows they
// change. Each request sends its wire shape and reads its reply; a reply of another type is an
// internal error; the coordinator and project-repositories rows come through the feed.
import { ApiError, type TaskRow } from "../../src/api";
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

const P = "remote:github.com/acme/app";
const wireRow = {
  identity: P,
  name: "app",
  token_choice: "none",
  placements: [],
  repositories: [{ id: "r1", label: "app", url: null, harness: true }],
};
const view = {
  id: "c1",
  name: "payments",
  projects: [P],
  runtime: { state: "not_started", attempts: 0 },
};

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), {
    random: () => 1,
  });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({
    id: 1,
    type: "subscribed",
    epoch: 7,
    seq: 1,
    snapshot: {
      epoch: 7,
      seq: 1,
      daemons: [],
      projects: [],
      locations: [],
      sessions: [],
    },
  });
  await snap;
  const lastId = () => transport.sent.at(-1)!.id as number;
  /** Sends `call`, checks the request, answers it with `reply`, returns the result. */
  const ask = async <T>(
    call: () => Promise<T>,
    request: Record<string, unknown>,
    reply: Record<string, unknown>,
  ) => {
    const pending = call();
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), ...request });
    transport.deliver({ id: lastId(), ...reply });
    return pending;
  };
  return { transport, api, lastId, ask };
}

const registry = { type: "project_registry", projects: [wireRow] };
const runtime = {
  type: "coordinator_runtime",
  runtime: { coordinator: "c1", state: "running", attempts: 0 },
};

describe("coordinators and repositories on the real client (#2778)", () => {
  it("sends each repository request and reads the registry back", async () => {
    const { api, ask } = await connected();
    const added = await ask(
      () => api.addProjectRepository(P, "https://github.com/acme/b", "main"),
      {
        type: "add_project_repository",
        project: P,
        url: "https://github.com/acme/b",
        default_branch: "main",
      },
      registry,
    );
    expect(added[0]!.repositories).toEqual([
      { id: "r1", label: "app", url: null, defaultBranch: null, harness: true },
    ]);
    await ask(
      () => api.addProjectRepository(P, "https://github.com/acme/c"),
      {
        type: "add_project_repository",
        project: P,
        url: "https://github.com/acme/c",
      },
      registry,
    );
    await ask(
      () => api.removeProjectRepository(P, "r2"),
      { type: "remove_project_repository", project: P, repository: "r2" },
      registry,
    );
    await ask(
      () => api.setProjectHarness(P, "r1"),
      { type: "set_project_harness", project: P, repository: "r1" },
      registry,
    );
    expect(
      await ask(
        () => api.listProjectWarnings(P),
        { type: "list_project_warnings", project: P },
        { type: "project_warnings", warnings: [] },
      ),
    ).toEqual([]);
  });

  it("sends each coordinator request and reads its reply", async () => {
    const { api, ask } = await connected();
    expect(
      await ask(
        () => api.listCoordinators(),
        { type: "list_coordinators" },
        { type: "coordinators", coordinators: [view] },
      ),
    ).toEqual([view]);
    const row = { id: "c1", name: "payments", projects: [P] };
    expect(
      await ask(
        () => api.createCoordinator("payments", [P]),
        { type: "create_coordinator", name: "payments", projects: [P] },
        { type: "coordinator", coordinator: row },
      ),
    ).toEqual(row);
    expect(
      await ask(
        () => api.setCoordinatorProjects("c1", [P]),
        { type: "set_coordinator_projects", coordinator: "c1", projects: [P] },
        { type: "coordinator", coordinator: row },
      ),
    ).toEqual({ outcome: "saved", row });
    const preview = { projects: [P], tasks: [], no_checks_green: [], needs_confirm: true };
    const change = { kind: "coordinator", coordinator: "c1", value: "not_required" } as const;
    expect(await ask(() => api.previewApproval(change), { type: "preview_approval", change }, { type: "approval_preview", preview })).toEqual(preview);
    const confirm = { projects: [P], tasks: [] };
    expect(
      await ask(
        () => api.setCoordinatorSetting("c1", { setting: "approval", value: "not_required" }, confirm),
        { type: "set_coordinator_setting", coordinator: "c1", setting: "approval", value: "not_required", confirm },
        { type: "confirmation_outdated", preview },
      ),
    ).toEqual({ outcome: "confirmation_outdated", preview });
    expect(
      await ask(
        () => api.setCoordinatorSetting("c1", { setting: "approval", value: null }),
        { type: "set_coordinator_setting", coordinator: "c1", setting: "approval", value: null },
        { type: "coordinator", coordinator: row },
      ),
    ).toEqual({ outcome: "saved", row });
    const lift = { setting: "approval", value: null } as const;
    expect(await ask(() => api.setTaskSetting("t1", lift, confirm), { type: "set_task_setting", task: "t1", ...lift, confirm }, { type: "confirmation_outdated", preview })).toEqual({ outcome: "confirmation_outdated", preview });
    const task = { id: "t1", coordinator: "c1", title: "t", project: P, phase: "todo", phase_since: 1, holds_slot: false, position: 1 };
    expect(await ask(() => api.setTaskSetting("t1", lift), { type: "set_task_setting", task: "t1", ...lift }, { type: "task", task })).toEqual({ outcome: "saved", row: task });
    const choices = { model: "opus", worker_effort: "low" };
    await ask(
      () => api.createCoordinator("payments", [P], choices),
      { type: "create_coordinator", name: "payments", projects: [P], choices },
      { type: "coordinator", coordinator: row },
    );
    await ask(
      () => api.setCoordinatorChoices("c1", choices),
      { type: "set_coordinator_choices", coordinator: "c1", choices },
      { type: "coordinator", coordinator: row },
    );
    await ask(
      () => api.setCoordinatorAutoFix("c1", false),
      { type: "set_coordinator_auto_fix", coordinator: "c1", on: false },
      { type: "coordinator", coordinator: row },
    );
    await ask(
      () => api.startCoordinatorSession("c1"),
      { type: "start_coordinator_session", coordinator: "c1" },
      runtime,
    );
    await ask(
      () => api.startCoordinatorSession("c1", "d1"),
      { type: "start_coordinator_session", coordinator: "c1", daemon: "d1" },
      runtime,
    );
    await ask(
      () => api.startCoordinator("c1"),
      { type: "start_coordinator", coordinator: "c1" },
      runtime,
    );
    await ask(
      () => api.removeCoordinator("c1"),
      { type: "remove_coordinator", coordinator: "c1", accept_loss: [] },
      runtime,
    );
  });

  it("asks before work is lost, and sends back what the user saw (#2915)", async () => {
    const { api, ask } = await connected();
    const unsaved = { read: "read", repositories: [] };
    const workers = [{ unit: "u1", project: P, branch: "feat/x", in_turn: true, digest: "d1", unsaved }];
    const loss = { type: "loss_confirmation", workers };
    expect(await ask(() => api.removeCoordinator("c1"), { type: "remove_coordinator", coordinator: "c1", accept_loss: [] }, loss)).toEqual({ outcome: "loss", workers });
    expect(await ask(() => api.removeCoordinator("c1", ["u1"]), { type: "remove_coordinator", coordinator: "c1", accept_loss: ["u1"] }, runtime)).toEqual({ outcome: "removed" });
    expect(await ask(() => api.discardWorkerPod("u1", ""), { type: "discard_worker_pod", unit: "u1", seen: "" }, loss)).toEqual({ outcome: "loss", workers });
    expect(await ask(() => api.discardWorkerPod("u1", "d1"), { type: "discard_worker_pod", unit: "u1", seen: "d1" }, { type: "ok" })).toEqual({ outcome: "discarded" });
    await ask(() => api.startWorkerSession("u1"), { type: "start_worker_session", unit: "u1" }, { type: "ok" });
  });

  it("sends the choice of the last size and passes on each refusal (#3079)", async () => {
    const { api, ask } = await connected();
    const sent = { type: "continue_at_last_size", unit: "u1" };
    await ask(() => api.continueAtLastSize("u1"), sent, { type: "ok" });
    for (const reason of ["not_waiting_for_room", "has_room", "last_size_unknown", "cluster_unavailable", "not_stored"]) {
      await expect(ask(() => api.continueAtLastSize("u1"), sent, { type: "error", code: "refused", reason, message: "no" })).rejects.toMatchObject({ code: "refused", reason });
    }
  });

  it("asks whether there is room for a proposal and passes on each answer and refusal (#3079)", async () => {
    const { api, ask } = await connected();
    const sent = { type: "get_proposal_room", proposal: "p1" };
    for (const answer of ["room", "no_room", "unknown"]) {
      expect(await ask(() => api.proposalRoom("p1"), sent, { type: "proposal_room", proposal: "p1", answer, at: 60 })).toEqual({ answer, at: 60 });
    }
    for (const reason of ["not_open", "not_a_larger_size"]) {
      await expect(ask(() => api.proposalRoom("p1"), sent, { type: "error", code: "refused", reason, message: "no" })).rejects.toMatchObject({ code: "refused", reason });
    }
  });

  it.each<[string, (api: RealOrchestratorApi) => Promise<unknown>]>([
    ["listProjectWarnings", (api) => api.listProjectWarnings(P)],
    ["listCoordinators", (api) => api.listCoordinators()],
    ["createCoordinator", (api) => api.createCoordinator("x", [P])],
    ["startCoordinator", (api) => api.startCoordinator("c1")],
    ["removeCoordinator", (api) => api.removeCoordinator("c1")],
  ])("reads a reply of another type to %s as internal", async (_, call) => {
    const { api, transport, lastId } = await connected();
    const pending = call(api);
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(pending).rejects.toEqual(new ApiError("internal"));
  });

  it("carries coordinator and project-repositories rows through the feed", async () => {
    const { api, transport } = await connected();
    const batches: unknown[] = [];
    api.subscribe(1, (b) => batches.push(...b));
    const repositories = { id: P, repositories: wireRow.repositories };
    transport.deliver({
      type: "changes",
      epoch: 7,
      changes: [
        {
          seq: 2,
          kind: "upsert",
          entity: { type: "coordinator", value: view },
        },
        {
          seq: 3,
          kind: "upsert",
          entity: { type: "project_repositories", value: repositories },
        },
        { seq: 4, kind: "remove", entity: { type: "coordinator", id: "c1" } },
        {
          seq: 5,
          kind: "remove",
          entity: { type: "project_repositories", id: P },
        },
      ],
    });
    expect(batches).toEqual([
      expect.objectContaining({
        seq: 2,
        kind: "upsert",
        entity: { type: "coordinator", value: view },
      }),
      expect.objectContaining({
        seq: 3,
        kind: "upsert",
        entity: { type: "project-repositories", value: repositories },
      }),
      expect.objectContaining({
        seq: 4,
        kind: "remove",
        entity: { type: "coordinator", id: "c1" },
      }),
      expect.objectContaining({
        seq: 5,
        kind: "remove",
        entity: { type: "project-repositories", id: P },
      }),
    ]);
  });
});

describe("the mock's coordinator selection (#2778)", () => {
  it("edits a coordinator's projects, refusing a non-owner and an unknown project", async () => {
    const mock = createMockApi();
    const o = mock.api.orchestrator;
    const { id } = await o.createCoordinator("payments", [
      "remote:github.com/acme-org/app",
    ]);
    await expect(
      o.setCoordinatorProjects(id, ["remote:github.com/acme/none"]),
    ).rejects.toMatchObject({ code: "refused", reason: "unknown_project" });
    expect(
      await o.setCoordinatorProjects(id, ["remote:github.com/acme-org/app"]),
    ).toMatchObject({
      outcome: "saved",
      row: { id, name: "payments", projects: ["remote:github.com/acme-org/app"] },
    });
    mock.control.setOwner(false);
    await expect(o.setCoordinatorProjects(id, [])).rejects.toEqual(
      new ApiError("forbidden"),
    );
  });

  it("moves the value in force of the tasks that follow the coordinator, not of one with its own", async () => {
    const { api, control } = createMockApi();
    const o = api.orchestrator;
    const { id } = await o.createCoordinator("payments", ["remote:github.com/acme-org/app"]);
    control.pushBatch(
      ["follows", "own"].map((task) => ({ kind: "upsert", entity: { type: "task", value: { id: task, coordinator: id, phase: "todo" } as TaskRow } })),
    );
    await o.setTaskAutoFix("own", "on");
    const seen: TaskRow[] = [];
    o.subscribe(0, (changes) => {
      for (const c of changes) if (c.kind === "upsert" && c.entity.type === "task") seen.push(c.entity.value);
    });
    seen.length = 0;

    await o.setCoordinatorAutoFix(id, false);

    expect(seen.map((t) => [t.id, t.auto_fix])).toEqual([["follows", { value: "default", in_force: false }]]);
  });

  it("labels a second repository with the same name apart", async () => {
    const o = createMockApi().api.orchestrator;
    const P2 = "remote:github.com/acme-org/app";
    await o.addProjectRepository(P2, "https://github.com/acme/app.git");
    const list = await o.addProjectRepository(
      P2,
      "https://github.com/other/app",
    );
    expect(
      list.find((p) => p.identity === P2)!.repositories.map((r) => r.label),
    ).toEqual(["app", "app-2", "app-3"]);
  });
});
