// #2061 T068: projects and worktrees on the real client, over a fake socket (contracts/projects-ws.md).
import { ApiError } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId, locationId, projectId } from "../../src/types";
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

describe("RealOrchestratorApi GitHub reads (#2061 M4c2)", () => {
  it("lists issues, and sends a search only when it has text", async () => {
    const { api, transport, lastId } = await connected();
    const all = api.listIssues(d1, p1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "list_issues", daemon: "d1", project: "d1:p1" });
    transport.deliver({ id: lastId(), type: "issues", issues: [{ number: 7, title: "Crash", labels: ["bug"], author: "ana", updated_at: "2026-11-30T10:00:00Z" }], total_open: 1, complete: true });
    await expect(all).resolves.toEqual({ issues: [{ number: 7, title: "Crash", labels: ["bug"], author: "ana", updatedAt: "2026-11-30T10:00:00Z" }], totalOpen: 1, complete: true });
    void api.listIssues(d1, p1, "  crash ").catch(() => undefined);
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_issues", search: "crash" });
    void api.listIssues(d1, p1, "   ").catch(() => undefined);
    expect(transport.sent.at(-1)).not.toHaveProperty("search");
  });

  it("passes a GitHub refusal's reason through", async () => {
    const { api, transport, lastId } = await connected();
    const refused = api.listIssues(d1, p1);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "gh_missing", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "gh_missing"));
  });

  it("waits past the usual deadline for a GitHub read", async () => {
    const { api, transport, clock, lastId } = await connected();
    const reading = api.reviewStatus(d1, p1);
    clock.advance(15_000);
    transport.deliver({
      id: lastId(),
      type: "review_status",
      pull_requests: true,
      issues: false,
      rows: [
        { location: "d1:p1#x", branch: "x", pull_request: { number: 9, title: "T", url: "https://github.com/o/r/pull/9", state: "open", checks: "failing", review: "approved", conflict: true }, issue: { number: 3, open: false } },
        { location: "d1:p1#y", branch: "y", pull_request: null, issue: null },
      ],
    });
    const got = await reading;
    expect(transport.sent.find((m) => m.type === "review_status")).toMatchObject({ daemon: "d1", project: "d1:p1" });
    expect(got.pullRequests).toBe(true);
    expect(got.issues).toBe(false);
    expect(got.rows.get(locationId("d1:p1#x"))).toEqual({ pullRequest: { number: 9, title: "T", url: "https://github.com/o/r/pull/9", state: "open", checks: "failing", review: "approved", conflict: true }, issue: { number: 3, open: false } });
    expect(got.rows.get(locationId("d1:p1#y"))).toEqual({});
  });
});

describe("RealOrchestratorApi Jira reads (#2061 M4c3b)", () => {
  it("lists tickets, and sends a search only when it has text", async () => {
    const { api, transport, lastId } = await connected();
    const all = api.listTickets(d1, p1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "list_tickets", daemon: "d1", project: "d1:p1" });
    transport.deliver({
      id: lastId(),
      type: "tickets",
      tickets: [
        { key: "ABC-7", number: 7, title: "Login fails", labels: ["bug"], updated_at: "2026-12-01T10:00:00.000+0000", author: "Ada", type_name: "Bug" },
        { key: "ABC-8", number: 8, title: "Theme", labels: [], updated_at: "2026-12-01T09:00:00.000+0000", author: "Bo", type_name: null },
      ],
      total_open: 2,
      complete: true,
    });
    await expect(all).resolves.toEqual({
      tickets: [
        { key: "ABC-7", number: 7, title: "Login fails", labels: ["bug"], updatedAt: "2026-12-01T10:00:00.000+0000", author: "Ada", typeName: "Bug" },
        { key: "ABC-8", number: 8, title: "Theme", labels: [], updatedAt: "2026-12-01T09:00:00.000+0000", author: "Bo" },
      ],
      totalOpen: 2,
      complete: true,
    });
    void api.listTickets(d1, p1, " ABC-7 ").catch(() => undefined);
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_tickets", search: "ABC-7" });
    void api.listTickets(d1, p1, "  ").catch(() => undefined);
    expect(transport.sent.at(-1)).not.toHaveProperty("search");
  });

  it("passes a Jira refusal's reason through, and waits past the usual deadline", async () => {
    const { api, transport, clock, lastId } = await connected();
    const refused = api.listTickets(d1, p1);
    clock.advance(15_000);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "no_token", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "no_token"));
  });
});
