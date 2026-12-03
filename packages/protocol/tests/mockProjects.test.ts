// #2061 T068: the mock's projects and worktrees behave as the contract says (contracts/projects-ws.md).
import { ApiError } from "../src/api";
import { createMockApi } from "../src/mock";
import { daemonId, projectId } from "../src/types";

const d1 = daemonId("d1");

describe("mock projects and worktrees (#2061 M4b)", () => {
  it("adds a repository as a project with its root worktree, and refuses a bad path", async () => {
    const { api } = createMockApi();
    await api.orchestrator.addProject(d1, "/home/u/src/app/");
    const snap = await api.orchestrator.getSnapshot();
    const added = snap.projects.at(-1)!;
    expect(added).toMatchObject({ daemonId: "d1", name: "app" });
    expect(snap.locations.filter((l) => l.projectId === added.id)).toEqual([expect.objectContaining({ isDefault: true, name: "app" })]);
    await expect(api.orchestrator.addProject(d1, "src/app")).rejects.toEqual(new ApiError("refused", "invalid_path"));
    await expect(api.orchestrator.addProject(d1, "/a/../b")).rejects.toEqual(new ApiError("refused", "invalid_path"));
    await expect(api.orchestrator.addProject(d1, "/home/u/not-a-repo")).rejects.toEqual(new ApiError("refused", "not_a_repository"));
  });

  it("adds a project by GitHub URL, and refuses a non-GitHub URL", async () => {
    const { api } = createMockApi();
    const id = await api.orchestrator.addProjectByUrl(d1, "https://github.com/Owner/Repo.git");
    const snap = await api.orchestrator.getSnapshot();
    expect(snap.projects.find((x) => x.id === id)).toMatchObject({ daemonId: "d1", name: "repo" });
    await expect(api.orchestrator.addProjectByUrl(d1, "https://gitlab.com/o/r")).rejects.toEqual(new ApiError("refused", "invalid_url"));
  });

  it("clones by URL: cloning until finished, then ready with its root worktree, or failed and retried", async () => {
    const { api, control } = createMockApi();
    const id = await api.orchestrator.addProjectByUrl(d1, "git@github.com:o/app.git");
    const project = async () => (await api.orchestrator.getSnapshot()).projects.find((x) => x.id === id);
    expect((await project())?.clone).toEqual({ state: "cloning", repo: "o/app" });
    control.finishClone(id, "unreachable");
    expect((await project())?.clone).toEqual({ state: "failed", repo: "o/app", reason: "unreachable" });
    await api.orchestrator.addProjectByUrl(d1, "https://github.com/o/app");
    expect((await project())?.clone).toEqual({ state: "cloning", repo: "o/app" });
    control.finishClone(id);
    expect((await project())?.clone).toBeUndefined();
    expect((await api.orchestrator.getSnapshot()).locations.filter((l) => l.projectId === id)).toEqual([expect.objectContaining({ isDefault: true, name: "app" })]);
    // Re-adding a ready project changes nothing; finishing a ready or unknown one is a no-op.
    expect(await api.orchestrator.addProjectByUrl(d1, "https://github.com/o/app")).toBe(id);
    control.finishClone(id, "other");
    control.finishClone(projectId("nope"));
    expect((await project())?.clone).toBeUndefined();
  });

  it("fails a repository it cannot see at once", async () => {
    const { api } = createMockApi();
    const id = await api.orchestrator.addProjectByUrl(d1, "https://github.com/o/no-access");
    const snap = await api.orchestrator.getSnapshot();
    expect(snap.projects.find((x) => x.id === id)?.clone).toEqual({ state: "failed", repo: "o/no-access", reason: "not_found_or_no_access" });
  });

  it("forgets a project with its worktrees and sessions", async () => {
    const { api } = createMockApi();
    const p = projectId("d1-p1");
    await api.orchestrator.forgetProject(d1, p);
    const snap = await api.orchestrator.getSnapshot();
    expect(snap.projects.some((x) => x.id === p)).toBe(false);
    expect(snap.locations.some((l) => l.projectId === p)).toBe(false);
    expect(snap.sessions.some((s) => s.locationId.startsWith("d1-p1-"))).toBe(false);
    await expect(api.orchestrator.forgetProject(d1, p)).rejects.toEqual(new ApiError("refused", "not_found"));
  });

  it("lists branches with those in use blocked, and creates a worktree on one", async () => {
    const { api } = createMockApi();
    const p = projectId("d1-p1");
    const rows = await api.orchestrator.listBranches(d1, p);
    expect(rows).toContainEqual({ name: "main", blocked: true });
    expect(rows).toContainEqual({ name: "develop", blocked: false });
    expect(rows).toContainEqual({ name: "release", remote: "origin", blocked: false });
    const id = await api.orchestrator.createWorktree(d1, p, "fix/login", "new");
    const snap = await api.orchestrator.getSnapshot();
    expect(snap.locations.find((l) => l.id === id)).toMatchObject({ projectId: p, name: "fix-login", branch: "fix/login" });
    await expect(api.orchestrator.createWorktree(d1, p, "fix/login", "new")).rejects.toEqual(new ApiError("refused", "already_exists"));
    await expect(api.orchestrator.createWorktree(d1, p, "  ", "new")).rejects.toEqual(new ApiError("refused", "invalid_branch"));
  });

  it("lists and searches issues, and reads review status with pull requests off on a second project", async () => {
    const { api } = createMockApi();
    const all = await api.orchestrator.listIssues(d1, projectId("d1-p1"));
    expect(all.complete).toBe(true);
    expect(all.issues.length).toBeGreaterThan(1);
    const hit = await api.orchestrator.listIssues(d1, projectId("d1-p1"), "theme");
    expect(hit).toMatchObject({ complete: false, issues: [{ number: 41 }] });
    const on = await api.orchestrator.reviewStatus(d1, projectId("d1-p1"));
    expect(on.pullRequests).toBe(true);
    expect([...on.rows.values()].some((r) => r.pullRequest)).toBe(true);
    const off = await api.orchestrator.reviewStatus(d1, projectId("d1-p2"));
    expect(off.pullRequests).toBe(false);
    expect([...off.rows.values()].every((r) => !r.pullRequest)).toBe(true);
  });
  it("lists and searches Jira tickets", async () => {
    const { api } = createMockApi();
    const all = await api.orchestrator.listTickets(d1, projectId("d1-p1"));
    expect(all.complete).toBe(true);
    expect(all.tickets.length).toBeGreaterThan(1);
    const hit = await api.orchestrator.listTickets(d1, projectId("d1-p1"), "abc-12");
    expect(hit).toMatchObject({ complete: false, tickets: [{ key: "ABC-12" }] });
    await expect(api.orchestrator.listTickets(d1, projectId("nope"))).rejects.toEqual(new ApiError("refused", "not_found"));
  });
});
