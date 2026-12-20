// #2778 M1 (T006, T013): coordinators and a project's repositories in the feed, the wire mapping
// and the mock's rules (contracts/client-api.md).
import { ApiError } from "../src/api";
import { createMockApi } from "../src/mock";
import { applyChanges, changeFromWire, snapshotFromWire, type Change, type Snapshot } from "../src";
import type { CoordinatorView } from "../src/generated/client-api";

const empty: Snapshot = { seq: 0, daemons: [], projects: [], locations: [], sessions: [] };

const view = (id: string, name: string, state = "not_started"): CoordinatorView => ({
  id,
  name,
  projects: ["remote:github.com/acme/a"],
  runtime: { attempts: 0, coordinator: id, name, placement: "", state },
});

describe("the reducer over coordinators and repositories (#2778, T006)", () => {
  it("upserts a coordinator by `value.id`, after its key, and replaces it in place", () => {
    const changes: Change[] = [
      { seq: 1, kind: "upsert", entity: { type: "coordinator", value: view("c2", "zeta") } },
      { seq: 2, kind: "upsert", entity: { type: "coordinator", value: view("c1", "alpha") } },
      { seq: 3, kind: "upsert", entity: { type: "coordinator", value: view("c3", "mid") }, afterKey: "c2" },
      { seq: 4, kind: "upsert", entity: { type: "coordinator", value: view("c2", "zeta", "running") } },
    ];
    const after = applyChanges(empty, changes);
    expect(after.coordinators!.map((c) => c.id)).toEqual(["c2", "c3", "c1"]);
    expect(after.coordinators![0]!.runtime.state).toBe("running");
    const removed = applyChanges(after, [{ seq: 5, kind: "remove", entity: { type: "coordinator", id: "c3" } }]);
    expect(removed.coordinators!.map((c) => c.id)).toEqual(["c2", "c1"]);
  });

  it("keeps each project's repositories by identity", () => {
    const repos = (n: number) => Array.from({ length: n }, (_, i) => ({ id: `r${i}`, label: `l${i}`, harness: i === 0 }));
    const after = applyChanges(empty, [
      { seq: 1, kind: "upsert", entity: { type: "project-repositories", value: { id: "p", repositories: repos(1) } } },
      { seq: 2, kind: "upsert", entity: { type: "project-repositories", value: { id: "p", repositories: repos(2) } } },
    ]);
    expect(after.projectRepositories).toEqual([{ id: "p", repositories: repos(2) }]);
    const gone = applyChanges(after, [{ seq: 3, kind: "remove", entity: { type: "project-repositories", id: "p" } }]);
    expect(gone.projectRepositories).toEqual([]);
  });

  it("maps both rows from the wire", () => {
    const snap = snapshotFromWire({ epoch: 1, seq: 4, daemons: [], projects: [], locations: [], sessions: [], coordinators: [view("c1", "a")], project_repositories: [{ id: "p", repositories: [] }] });
    expect(snap.coordinators).toHaveLength(1);
    expect(snap.projectRepositories).toEqual([{ id: "p", repositories: [] }]);
    expect(changeFromWire({ seq: 5, kind: "upsert", entity: { type: "project_repositories", value: { id: "p", repositories: [] } } })).toEqual({ seq: 5, kind: "upsert", entity: { type: "project-repositories", value: { id: "p", repositories: [] } } });
    expect(changeFromWire({ seq: 6, kind: "remove", entity: { type: "coordinator", id: "c1" } })).toEqual({ seq: 6, kind: "remove", entity: { type: "coordinator", id: "c1" } });
  });
});

describe("the mock's repositories (#2778, T013)", () => {
  const APP = "remote:github.com/acme-org/app";

  it("adds and removes a repository, pushes the row, and refuses each case by its code", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    const seen: Change[] = [];
    o.subscribe(0, (batch) => seen.push(...batch));
    const [first] = (await o.listProjectRegistry()).find((p) => p.identity === APP)!.repositories;
    expect(first).toMatchObject({ harness: true });
    const added = (await o.addProjectRepository(APP, "https://github.com/acme-org/Web.git")).find((p) => p.identity === APP)!.repositories;
    expect(added.map((r) => [r.label, r.harness])).toEqual([[first!.label, true], ["web", false]]);
    expect(seen.at(-1)).toMatchObject({ kind: "upsert", entity: { type: "project-repositories", value: { id: APP } } });
    const refused = (reason: string) => new ApiError("refused", reason);
    await expect(o.addProjectRepository(APP, "not a url")).rejects.toEqual(refused("invalid_repository_url"));
    await expect(o.addProjectRepository(APP, "https://github.com/acme-org/Web.git")).rejects.toEqual(refused("duplicate_repository"));
    await expect(o.removeProjectRepository(APP, "nope")).rejects.toEqual(refused("unknown_repository"));
    await expect(o.removeProjectRepository(APP, first!.id)).rejects.toEqual(refused("harness_repository"));
    await o.setProjectHarness(APP, added[1]!.id);
    await o.setProjectHarness(APP, first!.id);
    const left = (await o.removeProjectRepository(APP, added[1]!.id)).find((p) => p.identity === APP)!.repositories;
    expect(left).toHaveLength(1);
    await expect(o.removeProjectRepository(APP, first!.id)).rejects.toEqual(refused("last_repository"));
    await expect(o.listProjectWarnings(APP)).resolves.toEqual([]);
  });

  it("creates, starts and removes a coordinator through the feed", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    const made = await o.createCoordinator("payments", [APP]);
    await expect(o.createCoordinator("payments", [APP])).rejects.toEqual(new ApiError("refused", "duplicate_name"));
    await expect(o.createCoordinator(" ", [APP])).rejects.toEqual(new ApiError("refused", "invalid_name"));
    await o.startCoordinatorSession(made.id);
    expect((await o.getSnapshot()).coordinators![0]!.runtime.state).toBe("running");
    await o.removeCoordinator(made.id);
    expect(await o.listCoordinators()).toEqual([]);
  });
});
