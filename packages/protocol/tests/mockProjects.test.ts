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

describe("mock settings (#2061 M5d)", () => {
  it("changes only the named switches and keeps them per daemon", async () => {
    const { api } = createMockApi();
    const before = await api.orchestrator.getSettings(d1);
    const after = await api.orchestrator.updateSettings(d1, { jira: true });
    expect(after).toEqual({ ...before, jira: true });
    expect(await api.orchestrator.getSettings(d1)).toEqual(after);
  });
  it("refuses a save with io_failed while the control says so", async () => {
    const { api, control } = createMockApi();
    control.failSettingsSave(true);
    await expect(api.orchestrator.updateSettings(d1, { jira: true })).rejects.toEqual(new ApiError("refused", "io_failed"));
    control.failSettingsSave(false);
    await expect(api.orchestrator.updateSettings(d1, { jira: true })).resolves.toMatchObject({ jira: true });
  });
  it("stores a Jira token without reading it back, and removes it with null", async () => {
    const { api } = createMockApi();
    const p = projectId("d1-p1");
    expect(await api.orchestrator.getJiraToken(d1, p)).toBe(false);
    expect(await api.orchestrator.setJiraToken(d1, p, "ATATT3x")).toBe(true);
    expect(await api.orchestrator.getJiraToken(d1, p)).toBe(true);
    await expect(api.orchestrator.setJiraToken(d1, p, " ")).rejects.toEqual(new ApiError("refused", "invalid_token"));
    expect(await api.orchestrator.setJiraToken(d1, p, null)).toBe(false);
  });
  it("keeps the GitHub tokens opt-in and token state per daemon, refusing a blank token", async () => {
    const { api, control } = createMockApi();
    expect(await api.orchestrator.getGithubTokens(d1)).toEqual({ enabled: false, saved: false });
    expect(await api.orchestrator.setGithubTokensEnabled(d1, true)).toEqual({ enabled: true, saved: false });
    expect(await api.orchestrator.setGithubToken(d1, "github_pat_x")).toEqual({ enabled: true, saved: true });
    expect(await api.orchestrator.getGithubTokens(d1)).toEqual({ enabled: true, saved: true });
    await expect(api.orchestrator.setGithubToken(d1, "  ")).rejects.toEqual(new ApiError("refused", "invalid_token"));
    await expect(api.orchestrator.setGithubToken(d1, "two words")).rejects.toEqual(new ApiError("refused", "invalid_token"));
    control.failSettingsSave(true);
    await expect(api.orchestrator.setGithubTokensEnabled(d1, false)).rejects.toEqual(new ApiError("refused", "io_failed"));
    control.failSettingsSave(false);
    expect(await api.orchestrator.setGithubToken(d1, null)).toEqual({ enabled: true, saved: false });
  });
  it("answers the default label mapping, saves a new one and refuses a repeated label", async () => {
    const { api } = createMockApi();
    expect(await api.orchestrator.getLabelMapping(d1)).toContainEqual({ label: "bug", type: "fix" });
    expect(await api.orchestrator.setLabelMapping(d1, [{ label: " ci ", type: "ci" }])).toEqual([{ label: "ci", type: "ci" }]);
    expect(await api.orchestrator.getLabelMapping(d1)).toEqual([{ label: "ci", type: "ci" }]);
    await expect(api.orchestrator.setLabelMapping(d1, [{ label: "a", type: "fix" }, { label: "A", type: "feat" }])).rejects.toEqual(new ApiError("refused", "invalid_mapping"));
    await expect(api.orchestrator.setLabelMapping(d1, [{ label: "a", type: "nope" as never }])).rejects.toEqual(new ApiError("refused", "invalid_mapping"));
    expect(await api.orchestrator.setLabelMapping(d1, [{ label: "a", type: " fix " as never }])).toEqual([{ label: "a", type: "fix" }]);
  });
});
