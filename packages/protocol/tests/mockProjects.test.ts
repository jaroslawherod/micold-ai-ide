// #2061 T068: the mock's projects and worktrees behave as the contract says (contracts/projects-ws.md).
import { ApiError, JIRA_TOKEN_CREDENTIAL, type ReviewEdit } from "../src/api";
import { createMockApi } from "../src/mock";
import { daemonId, locationId, projectId } from "../src/types";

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

  it("keeps a forgotten project that has board limits of its own, and drops one without", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    const kept = async (url: string, own?: { limits: { plan: number | null } }) => {
      const id = await o.addProjectByUrl(d1, `https://${url}`);
      const listed = async () => (await o.listProjectRegistry()).find((p) => p.identity === `remote:${url}`);
      expect(await listed()).toBeDefined();
      if (own) await o.updateProject(`remote:${url}`, { kanban: own });
      await o.forgetProject(d1, id);
      return (await listed()) !== undefined;
    };
    expect(await kept("github.com/o/limited", { limits: { plan: 1 } })).toBe(true);
    expect(await kept("github.com/o/plain")).toBe(false);
    expect(await kept("github.com/o/reset", { limits: { plan: null } })).toBe(false);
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
  it("keeps the environment-include fields per daemon, the timeout inside the daemon's range", async () => {
    const { api } = createMockApi();
    const after = await api.orchestrator.updateSettings(d1, { envIncludeEnabled: false, envIncludeScriptPath: "/home/u/.profile", envIncludeTimeoutSecs: 0 });
    expect(after).toMatchObject({ envIncludeEnabled: false, envIncludeScriptPath: "/home/u/.profile" });
    expect(after.envIncludeTimeoutSecs).toBeGreaterThanOrEqual(1);
    expect(await api.orchestrator.getSettings(d1)).toEqual(after);
  });
  it("refuses a prompt template that does not parse, as the orchestrator does, and keeps the stored one", async () => {
    const { api } = createMockApi();
    await api.orchestrator.updateSettings(d1, { defaultPromptTemplate: "Fix {issue} {{x}}" });
    await expect(api.orchestrator.updateSettings(d1, { defaultPromptTemplate: "Fix {issu}" })).rejects.toEqual(new ApiError("refused", "unknown_placeholder"));
    await expect(api.orchestrator.updateSettings(d1, { defaultPromptTemplate: "Fix {issue" })).rejects.toEqual(new ApiError("refused", "unbalanced_brace"));
    expect((await api.orchestrator.getSettings(d1)).defaultPromptTemplate).toBe("Fix {issue} {{x}}");
    await expect(api.orchestrator.updateSettings(d1, { defaultPromptTemplate: "" })).resolves.toMatchObject({ defaultPromptTemplate: "" });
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

describe("mock changes (#2098)", () => {
  const worktree = async (api: ReturnType<typeof createMockApi>["api"]) => {
    const snap = await api.orchestrator.getSnapshot();
    const mine = snap.locations.filter((l) => l.projectId === projectId("d1-p1"));
    return { root: mine.find((l) => l.isDefault)!, tree: mine.find((l) => !l.isDefault)! };
  };

  it("lists the root against HEAD and a worktree against main", async () => {
    const { api } = createMockApi();
    const { root, tree } = await worktree(api);
    const rootList = await api.orchestrator.listChanges(d1, projectId("d1-p1"), root.id);
    expect(rootList.base).toEqual({ kind: "head" });
    expect(rootList).not.toHaveProperty("ahead");
    const list = await api.orchestrator.listChanges(d1, projectId("d1-p1"), tree.id);
    expect(list).toMatchObject({ base: { kind: "merge_base", branch: "main" }, ahead: 2, behind: 1, omitted: 0 });
    expect(list.total).toBe(list.files.length);
    expect(list.files.find((f) => f.status === "renamed")).toMatchObject({ from: "lib/old.ts" });
  });

  it("answers text, binary and too_large diffs, and a forced large one", async () => {
    const { api } = createMockApi();
    const { tree } = await worktree(api);
    const p = projectId("d1-p1");
    const text = await api.orchestrator.fileDiff(d1, p, tree.id, { path: "src/app.ts" });
    expect(text).toMatchObject({ kind: "text", hunks: [{ oldStart: 1 }] });
    await expect(api.orchestrator.fileDiff(d1, p, tree.id, { path: "assets/logo.png" })).resolves.toEqual({ kind: "binary" });
    await expect(api.orchestrator.fileDiff(d1, p, tree.id, { path: "data/big.json" })).resolves.toEqual({ kind: "too_large", added: 90000, removed: 10 });
    await expect(api.orchestrator.fileDiff(d1, p, tree.id, { path: "data/big.json" }, { forceLarge: true })).resolves.toMatchObject({ kind: "text" });
    await expect(api.orchestrator.fileDiff(d1, p, tree.id, { path: "elsewhere.txt" })).resolves.toEqual({ kind: "text", hunks: [] });
  });

  it("refuses an unknown location and a path outside it", async () => {
    const { api } = createMockApi();
    const { tree } = await worktree(api);
    const p = projectId("d1-p1");
    await expect(api.orchestrator.listChanges(d1, p, locationId("d1-p1#nowhere"))).rejects.toMatchObject({ code: "not_found" });
    await expect(api.orchestrator.fileDiff(d1, p, locationId("d1-p1#nowhere"), { path: "a" })).rejects.toMatchObject({ code: "not_found" });
    await expect(api.orchestrator.fileDiff(d1, p, tree.id, { path: "../x" })).rejects.toEqual(new ApiError("refused", "invalid_path"));
  });
});

describe("mock review comments (#2061 M5e2)", () => {
  const where = async () => {
    const { api } = createMockApi();
    const snap = await api.orchestrator.getSnapshot();
    const loc = snap.locations[0]!;
    return { api: api.orchestrator, daemon: d1, project: loc.projectId, location: loc.id };
  };
  const add = (text: string): ReviewEdit => ({ kind: "add", path: "a.txt", side: "new", start: 1, end: 2, quote: ["x", "y"], text });

  it("adds, edits, deletes and discards drafts, each answer the entry read after the edit", async () => {
    const { api, daemon, project, location } = await where();
    expect(await api.getReview(daemon, project, location)).toEqual({ comments: [], sending: false, marks: [] });
    const added = await api.editReview(daemon, project, location, add("  why? "));
    expect(added.comments).toHaveLength(1);
    expect(added.comments[0]).toMatchObject({ path: "a.txt", side: "new", start: 1, end: 2, text: "why?", status: "draft" });
    const id = added.comments[0]!.id;
    expect((await api.editReview(daemon, project, location, { kind: "set_text", id, text: "better" })).comments[0]!.text).toBe("better");
    expect((await api.getReview(daemon, project, location)).comments[0]!.text).toBe("better");
    expect((await api.editReview(daemon, project, location, { kind: "delete", id })).comments).toEqual([]);
    await api.editReview(daemon, project, location, add("one"));
    expect((await api.editReview(daemon, project, location, { kind: "discard_pending" })).comments).toEqual([]);
  });

  it("refuses a blank or malformed edit, an unknown comment and an unknown location, changing nothing", async () => {
    const { api, daemon, project, location } = await where();
    await api.editReview(daemon, project, location, add("keep"));
    const refused = (edit: Parameters<typeof api.editReview>[3], reason: string) => expect(api.editReview(daemon, project, location, edit)).rejects.toEqual(new ApiError("refused", reason));
    await refused(add("  "), "invalid_input");
    await refused({ kind: "add", path: "../x", side: "new", start: 1, end: 1, quote: [], text: "x" }, "invalid_input");
    await refused({ kind: "add", path: "a", side: "new", start: 3, end: 2, quote: [], text: "x" }, "invalid_input");
    await refused({ kind: "delete", id: "nope" }, "not_found");
    await refused({ kind: "add", path: "a", side: "new", start: 1, end: 3, quote: ["x"], text: "x" }, "invalid_input");
    await refused({ kind: "clear_sent", pr: 0 }, "invalid_input");
    await refused({ kind: "discard_pending", pr: 0 }, "invalid_input");
    const draft = (await api.getReview(daemon, project, location)).comments[0]!.id;
    await refused({ kind: "mark", id: draft, outcome: "applied", note: "" }, "refused");
    await refused({ kind: "mark", id: draft, outcome: "answered", note: "" }, "invalid_input");
    expect((await api.getReview(daemon, project, location)).comments).toHaveLength(1);
    await expect(api.getReview(daemon, project, "nope" as typeof location)).rejects.toEqual(new ApiError("not_found"));
  });
  it("marks only a sent comment, answers need a note, and a sent one cannot be edited or deleted", async () => {
    const { api: full, control } = createMockApi();
    const api = full.orchestrator;
    const loc = (await api.getSnapshot()).locations[0]!;
    const at = [d1, loc.projectId, loc.id] as const;
    const id = (await api.editReview(...at, add("why"))).comments[0]!.id;
    control.markReviewSent(loc.id);
    expect((await api.getReview(...at)).comments[0]!.status).toBe("sent");
    const refused = (edit: Parameters<typeof api.editReview>[3], reason: string) => expect(api.editReview(...at, edit)).rejects.toEqual(new ApiError("refused", reason));
    await refused({ kind: "set_text", id, text: "x" }, "refused");
    await refused({ kind: "delete", id }, "refused");
    await refused({ kind: "mark", id, outcome: "answered", note: " " }, "invalid_input");
    const answered = await api.editReview(...at, { kind: "mark", id, outcome: "answered", note: " no " });
    expect(answered.comments[0]).toMatchObject({ status: "answered", reply: "no" });
    await refused({ kind: "mark", id, outcome: "applied", note: "" }, "refused");
    expect((await api.editReview(...at, { kind: "clear_sent" })).comments).toEqual([]);
  });

  it("marks a changed file reviewed and unmarks it, refuses an unchanged one, and sends the drafts (#2061 M5e3)", async () => {
    const { api: full } = createMockApi();
    const api = full.orchestrator;
    const loc = (await api.getSnapshot()).locations[0]!;
    const at = [d1, loc.projectId, loc.id] as const;
    const changed = (await api.listChanges(...at)).files[0]!.path;
    expect((await api.setReviewed(...at, changed, true)).marks).toEqual([{ path: changed, current: true }]);
    expect((await api.getReview(...at)).marks).toEqual([{ path: changed, current: true }]);
    expect((await api.setReviewed(...at, changed, false)).marks).toEqual([]);
    await expect(api.setReviewed(...at, "not/changed.txt", true)).rejects.toEqual(new ApiError("refused", "not_changed"));
    for (const bad of ["../x", "/abs", "", "a//b"]) {
      await expect(api.setReviewed(...at, bad, false)).rejects.toEqual(new ApiError("refused", "invalid_input"));
      await expect(api.setReviewed(...at, bad, true)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    }
    await expect(api.sendReview(...at)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    await api.editReview(...at, add("why"));
    expect((await api.sendReview(...at)).comments[0]!.status).toBe("sent");
  });

  it("lists a pull request's files and marks them on the pull request, refused while status is off (#2061 M5e5)", async () => {
    const { api: full } = createMockApi();
    const api = full.orchestrator;
    const locations = (await api.getSnapshot()).locations;
    const loc = locations.find((l) => !l.isDefault)!;
    const root = locations.find((l) => l.isDefault && l.projectId === loc.projectId)!;
    const at = [d1, loc.projectId, loc.id] as const;
    const list = await api.listPrChanges(d1, loc.projectId, 101);
    expect(list.total).toBe(list.files.length);
    expect(list.files.every((f) => !f.untracked)).toBe(true);
    const file = list.files[0]!.path;
    expect((await api.setReviewed(...at, file, true, 101)).marks).toEqual([{ path: file, pr: 101, current: true }]);
    expect((await api.setReviewed(...at, file, true)).marks).toEqual([{ path: file, current: true }, { path: file, pr: 101, current: true }]);
    expect((await api.setReviewed(...at, file, false, 101)).marks).toEqual([{ path: file, current: true }]);
    await expect(api.setReviewed(...at, "not/changed.txt", true, 101)).rejects.toEqual(new ApiError("refused", "not_changed"));
    await expect(api.listPrChanges(d1, loc.projectId, 0)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    await expect(api.setReviewed(d1, root.projectId, root.id, file, true, 101)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    await expect(api.setReviewed(...at, file, true, 0)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    await expect(api.listPrChanges(d1, projectId("d1-p2"), 101)).rejects.toEqual(new ApiError("refused", "github_disabled"));
    await expect(api.listPrChanges(d1, projectId("nowhere"), 101)).rejects.toMatchObject({ code: "not_found" });
  });
});

describe("mock pull request diff, anchors and send (#2061 M5e6b)", () => {
  it("reads a file's diff with its head, anchors a comment on it and sends only that pull request's drafts", async () => {
    const { api: full } = createMockApi();
    const api = full.orchestrator;
    const locations = (await api.getSnapshot()).locations;
    const projectLocations = (project: string) => locations.filter((l) => l.projectId === project);
    const loc = locations.find((l) => !l.isDefault)!;
    const root = locations.find((l) => l.isDefault && l.projectId === loc.projectId)!;
    const at = [d1, loc.projectId, loc.id] as const;
    const pr = 100 + projectLocations(loc.projectId).indexOf(loc);
    const file = (await api.listPrChanges(d1, loc.projectId, pr)).files.find((f) => !f.binary && !f.large)!.path;
    const read = await api.prFileDiff(...at, pr, file);
    expect(read.pr).toMatchObject({ number: pr, headBranch: loc.branch });
    expect(read.pr.headCommit).toMatch(/^[0-9a-f]{40}$/);
    const anchor = { number: pr, headBranch: read.pr.headBranch, headCommit: read.pr.headCommit };
    const added = await api.editReview(...at, { kind: "add", path: file, side: "new", start: 1, end: 1, quote: ["x"], text: "why?", pr: anchor });
    expect(added.comments).toMatchObject([{ pr, status: "draft" }]);
    await expect(api.editReview(...at, { kind: "add", path: file, side: "new", start: 1, end: 1, quote: ["x"], text: "why?", pr: { ...anchor, headCommit: "nothex" } })).rejects.toEqual(new ApiError("refused", "invalid_input"));
    // The working tree has no draft: its send is refused, the pull request's is not.
    await expect(api.sendReview(...at)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    await expect(api.sendReview(...at, pr + 50)).rejects.toEqual(new ApiError("refused", "pr_not_found"));
    expect((await api.sendReview(...at, pr)).comments).toMatchObject([{ pr, status: "sent" }]);

    await expect(api.prFileDiff(...at, pr + 50, file)).rejects.toEqual(new ApiError("refused", "pr_not_found"));
    await expect(api.prFileDiff(...at, pr, "not/in/pr.txt")).rejects.toEqual(new ApiError("refused", "not_in_pr"));
    await expect(api.prFileDiff(...at, 0, file)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    await expect(api.prFileDiff(d1, root.projectId, root.id, pr, file)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    await expect(api.prFileDiff(d1, loc.projectId, locationId("nowhere"), pr, file)).rejects.toMatchObject({ code: "not_found" });
  });
});

describe("mock setup (#2061 M6a2)", () => {
  it("holds a command, runs it, follows state and output, and stops a sleeping run", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    const snap = await o.getSnapshot();
    const loc = snap.locations[0]!;
    const where = { daemon: d1, project: loc.projectId, location: loc.id };
    expect(await o.getProjectSetup(d1, loc.projectId)).toBeNull();
    await expect(o.runSetup(where)).rejects.toEqual(new ApiError("refused", "invalid_input"));
    expect(await o.setProjectSetup(d1, loc.projectId, "  mise install  ")).toBe("mise install");
    const events: string[] = [];
    o.openSetup(where).onEvent((e) => events.push(e.type === "changed" || e.type === "opened" ? `${e.type}:${e.run?.state ?? "none"}` : e.type));
    await Promise.resolve();
    await o.runSetup(where);
    await Promise.resolve();
    expect(events).toEqual(["opened:none", "changed:running", "output", "output", "changed:succeeded"]);
    await o.setProjectSetup(d1, loc.projectId, "sleep 9");
    await o.runSetup(where);
    await expect(o.runSetup(where)).rejects.toEqual(new ApiError("refused", "busy"));
    await o.stopSetup(where);
    await Promise.resolve();
    expect(events.at(-1)).toBe("changed:stopped");
    await expect(o.stopSetup(where)).rejects.toEqual(new ApiError("refused", "not_found"));
    expect(await o.setProjectSetup(d1, loc.projectId, null)).toBeNull();
  });
});

describe("mock project tracker (#2341)", () => {
  const APP = "remote:github.com/acme-org/app";

  it("names a saved Jira token among the credentials a delete removes", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    await o.updateProject(APP, { placements: [] });
    expect(await o.setProjectJiraToken(APP, "s3cret")).toBe(true);
    await expect(o.deleteProject(APP, [])).rejects.toMatchObject({ code: "refused" });
    const left = await o.deleteProject(APP, [JIRA_TOKEN_CREDENTIAL]);
    expect(left.some((p) => p.identity === APP)).toBe(false);
  });

  it("refuses a non-owner and an unknown project as the orchestrator does", async () => {
    const { api, control } = createMockApi();
    const o = api.orchestrator;
    await expect(o.setProjectJiraToken("remote:github.com/acme-org/nope", "x")).rejects.toMatchObject({ code: "refused" });
    control.setOwner(false);
    await expect(o.setProjectJiraToken(APP, "x")).rejects.toMatchObject({ code: "forbidden" });
    await expect(o.dismissTrackerNotice(APP)).rejects.toMatchObject({ code: "forbidden" });
  });

  it("rateLimitNext rate-limits exactly the next enrollment token request", async () => {
    const { api, control } = createMockApi();
    control.rateLimitNext();
    await expect(api.orchestrator.createEnrollmentToken()).rejects.toEqual(new ApiError("rate_limited", "session_rate"));
    await expect(api.orchestrator.createEnrollmentToken()).resolves.toBeDefined();
  });

  // #2630: the mock has no relay, so a restart with refresh of a session whose project has upstreams
  // mapped reports the relay-unavailable notice, and one without reports none.
  it("restart with refresh: relay-unavailable notice naming the mapped upstreams, none when unmapped", async () => {
    const { api } = createMockApi();
    const session = (await api.orchestrator.getSnapshot()).sessions[0]!;
    const notice = async () => (await api.orchestrator.getSnapshot()).sessions.find((x) => x.id === session.id)!.bindingNotice;
    await api.orchestrator.restartSession({ daemon: d1, session: session.id });
    expect(await notice()).toBeUndefined();
    await api.orchestrator.addUpstreamCredential({ name: "docs", url: "https://mcp.example.com/mcp", auth: { header: "Authorization", scheme: "Bearer" }, value: "v" });
    await api.orchestrator.mapProjectUpstreams("remote:github.com/acme-org/app", ["docs"]);
    await api.orchestrator.restartSession({ daemon: d1, session: session.id });
    expect(await notice()).toEqual({ kind: "relay_unavailable", upstreams: ["docs"] });
    await api.orchestrator.mapProjectUpstreams("remote:github.com/acme-org/app", []);
    await api.orchestrator.restartSession({ daemon: d1, session: session.id });
    expect(await notice()).toBeUndefined();
  });
});
