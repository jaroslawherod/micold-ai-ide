// #2061 T068: projects and worktrees on the real client, over a fake socket (contracts/projects-ws.md).
import { ApiError } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId, projectId } from "../../src/types";
import { FakeClock, FakeTransport } from "../fakes";

const location = (extra: Record<string, unknown> = {}) => ({ id: "d1:p1#x", project_id: "d1:p1", name: "x", branch: "x", is_default: false, ...extra });

async function connected(locations: unknown[] = []) {
  const transport = new FakeTransport();
  const clock = new FakeClock();
  const api = new RealOrchestratorApi(transport, clock, { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations, sessions: [] } });
  const lastId = () => transport.sent.at(-1)!.id as number;
  return { transport, clock, api, lastId, snap: await snap };
}

const d1 = daemonId("d1");
const p1 = projectId("d1:p1");

describe("RealOrchestratorApi projects and worktrees (#2061 M4b)", () => {
  it("adds a project and passes a refusal's reason through", async () => {
    const { api, transport, lastId } = await connected();
    const added = api.addProject(d1, "/home/u/src/app");
    expect(transport.sent.at(-1)).toMatchObject({ type: "add_project", daemon: "d1", path: "/home/u/src/app" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(added).resolves.toBeUndefined();
    const refused = api.addProject(d1, "/tmp");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "not_a_repository", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "not_a_repository"));
  });

  it("adds a project by GitHub URL and resolves with its id (#2081)", async () => {
    const { api, transport, lastId } = await connected();
    const added = api.addProjectByUrl(d1, "https://github.com/o/r");
    expect(transport.sent.at(-1)).toMatchObject({ type: "add_project", daemon: "d1", url: "https://github.com/o/r" });
    expect(transport.sent.at(-1)).not.toHaveProperty("path");
    transport.deliver({ id: lastId(), type: "project_added", project: "d1:remote:github.com/o/r" });
    await expect(added).resolves.toBe("d1:remote:github.com/o/r");
    const refused = api.addProjectByUrl(d1, "https://gitlab.com/o/r");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "invalid_url", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "invalid_url"));
  });

  it("waits longer than a usual request for add_project", async () => {
    const { api, clock, transport } = await connected();
    let settled = false;
    const added = api.addProject(d1, "/r").catch((e: ApiError) => {
      settled = true;
      throw e;
    });
    clock.advance(15_000);
    await Promise.resolve();
    expect(settled).toBe(false);
    transport.deliver({ type: "pong" }); // the socket stays alive
    clock.advance(15_000);
    transport.deliver({ type: "pong" });
    clock.advance(15_000);
    transport.deliver({ type: "pong" });
    clock.advance(15_000);
    transport.deliver({ type: "pong" });
    clock.advance(15_000);
    await expect(added).rejects.toEqual(new ApiError("timeout"));
  });

  it("forgets a project", async () => {
    const { api, transport, lastId } = await connected();
    const forgotten = api.forgetProject(d1, p1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "forget_project", daemon: "d1", project: "d1:p1" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(forgotten).resolves.toBeUndefined();
  });

  it("lists branches, local and remote, with the blocked flag", async () => {
    const { api, transport, lastId } = await connected();
    const rows = api.listBranches(d1, p1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_branches", daemon: "d1", project: "d1:p1" });
    transport.deliver({ id: lastId(), type: "branches", rows: [{ name: "main", blocked: true, remote: null }, { name: "feature/y", remote: "origin", blocked: false }] });
    await expect(rows).resolves.toEqual([{ name: "main", blocked: true }, { name: "feature/y", remote: "origin", blocked: false }]);
  });

  it("creates a worktree from each source and waits minutes, not seconds, for it", async () => {
    const { api, transport, clock, lastId } = await connected();
    const made = api.createWorktree(d1, p1, "fix-login", "new");
    expect(transport.sent.at(-1)).toMatchObject({ type: "create_worktree", daemon: "d1", project: "d1:p1", branch: "fix-login", from: "new" });
    clock.advance(15_000); // past the usual 10 s request deadline, before the ping
    transport.deliver({ id: lastId(), type: "worktree_created", location: "d1:p1#fix-login" });
    await expect(made).resolves.toBe("d1:p1#fix-login");
    void api.createWorktree(d1, p1, "feature/y", { remote: "origin" }).catch(() => undefined);
    expect(transport.sent.at(-1)).toMatchObject({ from: { remote: "origin" } });
    const blank = api.createWorktree(d1, p1, " ", "local");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "invalid_branch", message: "x" });
    await expect(blank).rejects.toMatchObject({ code: "refused", reason: "invalid_branch" });
  });

  it("carries a worktree's status and leaves a clean one without it", async () => {
    const { snap } = await connected([location({ status: "missing" }), location({ id: "d1:p1#y", status: "clean" })]);
    expect(snap.locations[0]!.status).toBe("missing");
    expect(snap.locations[1]).not.toHaveProperty("status");
  });
});
