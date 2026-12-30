// #2121: the mock's fixtures keep the shape of the real API contract. Each fixture is encoded as the
// daemon's wire reply (typed by the generated contract, so a field the contract drops or renames fails
// the typecheck), decoded by the real client, and must come out equal to what the mock returns.
import type { UserRow as WireUserRow, ChangedFile as WireChangedFile, FileDiff as WireFileDiff, Hunk as WireHunk } from "../src/generated/client-api";
import { ApiError, type FileDiff, type Hunk } from "../src/api";
import { createMockApi } from "../src/mock";
import { buildFixture, mockChanges, mockDiff, mockPrChanges } from "../src/mock/fixture";
import { RealOrchestratorApi } from "../src/real/RealOrchestratorApi";
import { daemonId, locationId, projectId } from "../src/types";
import { FakeClock, FakeTransport } from "./fakes";
import frames from "./vectors/default-models-frames.json";
import resolution from "./vectors/default-models.json";

const d1 = daemonId("d1");
const p1 = projectId("d1:p1");
const loc = locationId("d1:p1#fix");

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  return { transport, api, lastId: () => transport.sent.at(-1)!.id as number };
}

const wireHunk = (h: Hunk): WireHunk => ({
  old_start: h.oldStart,
  old_len: h.oldLen,
  new_start: h.newStart,
  new_len: h.newLen,
  section: h.section,
  lines: h.lines,
  old_no_newline: h.oldNoNewline,
  new_no_newline: h.newNoNewline,
});
const wireDiff = (d: FileDiff): WireFileDiff => (d.kind === "text" ? { kind: "text", hunks: d.hunks.map(wireHunk) } : d);

describe("the mock keeps the real API contract's shapes (#2121)", () => {
  it("the users list decodes to the mock's list (#1953 FR-012)", async () => {
    const { api, transport, lastId } = await connected();
    const mock = await createMockApi().api.orchestrator.listUsers();
    const rows: WireUserRow[] = mock.map((u) => ({
      id: u.id,
      name: u.name,
      role: u.role,
      created_at: u.createdAt,
      identities: u.identities.map((i) => ({ provider: i.provider, email: i.email, verified: i.verified, subject: i.subject })),
    }));
    const listing = api.listUsers();
    transport.deliver({ id: lastId(), type: "users", rows });
    await expect(listing).resolves.toEqual(mock);
  });

  it.each([
    ["the project root", true],
    ["a worktree", false],
  ])("%s: the change list decodes to the mock's list", async (_name, isRoot) => {
    const { api, transport, lastId } = await connected();
    const mock = mockChanges(isRoot);
    const listing = api.listChanges(d1, p1, loc);
    const files: WireChangedFile[] = mock.files;
    transport.deliver({ id: lastId(), type: "change_list", ...mock, files });
    await expect(listing).resolves.toEqual(mock);
  });

  it("the pull request's files decode to the mock's list", async () => {
    const { api, transport, lastId } = await connected();
    const mock = mockPrChanges();
    const listing = api.listPrChanges(d1, p1, 7);
    const files: WireChangedFile[] = mock.files;
    transport.deliver({ id: lastId(), type: "pr_change_list", ...mock, files });
    await expect(listing).resolves.toEqual(mock);
  });

  it.each([true, false])("every listed file's diff (forceLarge %s) decodes to the mock's diff", async (forceLarge) => {
    const { api, transport, lastId } = await connected();
    const paths = [...mockChanges(true).files, ...mockChanges(false).files, { path: "unlisted.txt" }].map((f) => f.path);
    for (const path of paths) {
      const mock = mockDiff(path, forceLarge);
      const diff = api.fileDiff(d1, p1, loc, { path }, { forceLarge });
      transport.deliver({ id: lastId(), type: "file_diff", diff: wireDiff(mock) });
      await expect(diff).resolves.toEqual(mock);
    }
  });

  // #2174 T040 (FR-022): the fixture's worktrees cover the three parent cases the sidebar tree nests by.
  // The wire mapping of `parent_id` is covered in wire.test.ts.
  it("the fixture's locations cover a listed parent, an unlisted one and none", () => {
    const snap = buildFixture();
    const ids = new Set(snap.locations.map((l) => l.id));
    const worktrees = snap.locations.filter((l) => !l.isDefault);
    const listed = worktrees.filter((l) => l.parentId !== undefined && ids.has(l.parentId));
    expect(listed.length).toBeGreaterThan(0);
    for (const l of listed) expect(snap.locations.find((p) => p.id === l.parentId)!.projectId).toBe(l.projectId);
    expect(worktrees.some((l) => l.parentId !== undefined && !ids.has(l.parentId))).toBe(true);
    expect(worktrees.some((l) => l.parentId === undefined)).toBe(true);
    expect(snap.locations.filter((l) => l.isDefault).every((l) => l.parentId === undefined)).toBe(true);
  });
});

describe("the mock's default models (#2992)", () => {
  const ofRole = { owner: "owner", operator: "operator", viewer: "viewer" } as const;

  it("answers and pushes every shared frame as the orchestrator does", async () => {
    const { api, control } = createMockApi();
    const o = api.orchestrator;
    expect((await o.getSnapshot()).defaultModels).toEqual(frames.first);
    const seen: unknown[] = [];
    o.subscribe(0, (batch) => seen.push(...batch));
    for (const step of frames.steps) {
      seen.length = 0;
      control.setRole(ofRole[step.role as keyof typeof ofRole]);
      const call = o.setDefaultModel(step.send.role as "coordinator" | "worker", step.send.model === "default" ? null : step.send.model);
      if (step.answer.type === "default_models") await expect(call).resolves.toEqual(step.answer.default_models);
      else await expect(call).rejects.toEqual(new ApiError(step.answer.code as "refused", (step.answer as { reason?: string }).reason));
      expect(seen).toEqual(step.changes.map((c) => ({ seq: expect.any(Number), kind: "default-models", defaultModels: c.default_models })));
    }
    expect((await o.getSnapshot()).defaultModels).toEqual(frames.last);
  });

  it.each(resolution.map((row) => [row.name, row] as const))("%s", async (_name, row) => {
    const { api, control } = createMockApi();
    const o = api.orchestrator;
    await o.setDefaultModel("coordinator", row.defaults.coordinator);
    await o.setDefaultModel("worker", row.defaults.worker);
    const project = (await o.listProjectRegistry())[0]!.identity;
    const { id } = await o.createCoordinator("api", [project], row.choices);
    await o.startCoordinatorSession(id);
    if (row.session === "worker") control.startWorker(id, row.named);
    const snap = await o.getSnapshot();
    const started = row.session === "worker" ? snap.children!.find((c) => c.coordinator === id)!.session : snap.coordinators!.find((c) => c.id === id)!.runtime.session;
    const session = snap.sessions.find((s) => s.id === started)!;
    expect({ model: session.model ?? null, effort: session.effort ?? null }).toEqual({ model: row.model, effort: row.effort });
  });

  it("a running session keeps its model when a default changes", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    await o.setDefaultModel("coordinator", "opus");
    const project = (await o.listProjectRegistry())[0]!.identity;
    const { id } = await o.createCoordinator("api", [project]);
    await o.startCoordinatorSession(id);
    const before = (await o.getSnapshot()).sessions;
    await o.setDefaultModel("coordinator", "haiku");
    await o.startCoordinatorSession(id);
    expect((await o.getSnapshot()).sessions).toEqual(before);
  });

  const NOTHING = ["not_yet", "before_recording", "other_cli", "old_daemon", "none_in_period"] as const;
  const sum = (rows: { figures: { total: number } }[]) => rows.reduce((n, r) => n + r.figures.total, 0);

  it("a task's token use decodes to the mock's, and its parts and sources add up to the total (#3141)", async () => {
    const { api, transport, lastId } = await connected();
    const mock = createMockApi();
    mock.control.pushChange({ kind: "upsert", entity: { type: "task", value: { id: "use-task", title: "Fix it", project: "p", coordinator: "c", phase: "done" } as never } });
    const view = await mock.api.orchestrator.getTokenUse({ kind: "task", id: "use-task" }, "all");
    const asked = api.getTokenUse({ kind: "task", id: "use-task" }, "all");
    expect(transport.sent.at(-1)).toMatchObject({ type: "get_token_use", subject: { kind: "task", id: "use-task" }, period: "all" });
    transport.deliver({ id: lastId(), type: "token_use", view });
    await expect(asked).resolves.toEqual(view);

    expect(view.name).toBe("Fix it");
    expect(new Set(view.parts.map((p) => p.part))).toEqual(new Set(["plan", "implementation", "ci", "ci_fixes", "review_changes", "conflict_fixes", "review_and_ship", "other"]));
    expect(view.parts.filter((p) => p.part === "ci_fixes").map((p) => p.round).sort()).toEqual([1, 2]);
    expect(view.subagents.total).toBeGreaterThan(0);
    expect(view.sources.map((s) => s.source).sort()).toEqual(["claude_code", "conversation", "harness", "micold"]);
    expect(sum(view.parts)).toBe(view.total.total);
    expect(sum(view.sources)).toBe(view.total.total);
    for (const s of view.sources) expect(sum(s.items)).toBe(s.figures.total);
    expect(view.total.input + view.total.written + view.total.read + view.total.output).toBe(view.total.total);
    expect(view.outputs.some((o) => o.label.length >= 80)).toBe(true);
  });

  it.each(NOTHING)("a session with nothing to show says why: %s (#3141)", async (nothing) => {
    const { api } = createMockApi();
    const view = await api.orchestrator.getTokenUse({ kind: "session", id: `use-${nothing}` }, "all");
    expect(view.nothing).toBe(nothing);
    expect(view.total.total).toBe(0);
    expect(view.parts).toEqual([]);
  });

  it("the token use of a thing the mock does not have is refused (#3141)", async () => {
    const { api } = createMockApi();
    await expect(api.orchestrator.getTokenUse({ kind: "task", id: "none" }, "all")).rejects.toMatchObject({ code: "not_found" });
  });

  const APP = "remote:github.com/acme-org/app";
  const PERIODS = ["d7", "d30", "d90", "all"] as const;
  const rowTotal = (rows: { kind: string; figures: { total: number } }[], kind: string) => sum(rows.filter((r) => r.kind === kind));

  it("a project's token use has its tasks and sessions without one, for every period (#3141)", async () => {
    const { api } = createMockApi();
    let smaller = 0;
    for (const period of PERIODS) {
      const view = await api.orchestrator.getTokenUse({ kind: "project", id: APP }, period);
      expect(view.name).toBe("app");
      expect(sum(view.parts)).toBe(view.total.total);
      expect(sum(view.sources)).toBe(view.total.total);
      for (const s of view.sources) expect(sum(s.items)).toBe(s.figures.total);
      expect(sum(view.rows)).toBe(view.total.total);
      expect(view.rows.filter((r) => r.kind === "task").length).toBeGreaterThan(1);
      expect(view.rows.filter((r) => r.kind === "session")[0]?.parts).toEqual([]);
      expect(view.beside!.total).toBeGreaterThan(0);
      expect(view.coordinators.map((c) => c.name === null || c.name === undefined)).toContain(true);
      expect(view.total.total).toBeGreaterThan(smaller);
      smaller = view.total.total;
    }
  });

  it("a coordinator's token use has every part, its sessions, the tasks it handed out and the measurements (#3141)", async () => {
    const { api } = createMockApi();
    const { id } = await api.orchestrator.createCoordinator("release", [APP]);
    const view = await api.orchestrator.getTokenUse({ kind: "coordinator", id }, "d30");
    expect(view.name).toBe("release");
    expect(new Set(view.parts.map((p) => p.part))).toEqual(new Set(["user", "worker_questions", "worker_reports", "returned_work", "other_events", "start"]));
    expect(view.parts.every((p) => p.turns > 0)).toBe(true);
    expect(sum(view.parts)).toBe(view.total.total);
    expect(sum(view.sources)).toBe(view.total.total);
    expect(rowTotal(view.rows, "session")).toBe(view.total.total);
    expect(rowTotal(view.rows, "task")).toBe(view.beside!.total);
    const m = view.measures;
    expect(m.startup.some((s) => s.not_used)).toBe(true);
    expect(m.peak!.tokens).toBeGreaterThan(0);
    for (const list of [m.rebuilds, m.rebuild_causes, m.compactions, m.agents, m.failed]) expect(list.length).toBeGreaterThan(0);
    expect(m.ci_rounds).toEqual([]);
    const project = await api.orchestrator.getTokenUse({ kind: "project", id: APP }, "d30");
    expect(project.measures.ci_rounds.map((r) => r.round)).toEqual([1, 2]);
  });

  it("a removed coordinator keeps its record (#3141)", async () => {
    const { api } = createMockApi();
    const view = await api.orchestrator.getTokenUse({ kind: "coordinator", id: "use-removed" }, "d30");
    expect(view.removed).toBe(true);
    expect(view.name ?? null).toBeNull();
    expect(view.total.total).toBeGreaterThan(0);
  });

  it("a project or coordinator the mock does not have is refused (#3141)", async () => {
    const { api } = createMockApi();
    for (const kind of ["project", "coordinator"] as const) await expect(api.orchestrator.getTokenUse({ kind, id: "none" }, "d30")).rejects.toMatchObject({ code: "not_found" });
  });

  it("every row of a project or a coordinator opens a page (#3141)", async () => {
    const { api } = createMockApi();
    const rows = [
      ...(await api.orchestrator.getTokenUse({ kind: "project", id: APP }, "d30")).rows,
      ...(await api.orchestrator.getTokenUse({ kind: "coordinator", id: "use-removed" }, "d30")).rows,
    ];
    for (const r of rows) expect((await api.orchestrator.getTokenUse({ kind: r.kind, id: r.id }, "all")).total.total).toBeGreaterThan(0);
  });

  const RULES = ["oversized_output", "read_again", "never_used", "cache_rebuilt", "subagent_return", "ci_fixes"];
  const project = { kind: "project", id: APP } as const;
  const coordinator = { kind: "coordinator", id: "use-removed" } as const;
  const today = () => Math.floor(Date.now() / 86_400_000);

  it("suggests every rule for a project, all but CI fixes for a coordinator, with owners and evidence (#3141)", async () => {
    const { api } = createMockApi();
    const view = await api.orchestrator.getTokenUse(project, "d30");
    expect(new Set(view.suggestions.map((s) => s.rule))).toEqual(new Set(RULES));
    expect(view.suggestions.length).toBeGreaterThan(5);
    expect(new Set(view.suggestions.map((s) => s.owner))).toEqual(new Set(["micold", "project"]));
    expect(view.suggestions.map((s) => s.weighted)).toEqual(view.suggestions.map((s) => s.weighted).sort((a, b) => b - a));
    expect(view.suggestions.find((s) => s.rule === "cache_rebuilt")!.tokens).toBe(0);
    expect(view.suggestions.find((s) => s.rule === "never_used")!.evidence).toBeNull();
    const fixes = view.suggestions.find((s) => s.rule === "ci_fixes")!;
    expect(fixes.evidence!.task).toBe("use-task-1");
    const theirs = await api.orchestrator.getTokenUse(coordinator, "d30");
    expect(new Set(theirs.suggestions.map((s) => s.rule))).toEqual(new Set(RULES.filter((r) => r !== "ci_fixes")));
    expect(theirs.suggestions.some((s) => s.owner === "coordinator")).toBe(true);
  });

  it("has done suggestions compared per task and per turn, missing sides and a not useful one (#3141)", async () => {
    const { api } = createMockApi();
    const view = await api.orchestrator.getTokenUse(project, "d30");
    const compared = view.done.find((d) => d.compare.before)!;
    expect(compared.compare.after).toBeTruthy();
    expect(compared.still_occurs).toBe(true);
    expect(compared.compare.left_out).toBeGreaterThan(0);
    const missing = view.done.find((d) => !d.compare.before)!;
    expect(missing.compare.after).toBeNull();
    expect(missing.compare.missing_after).toBeGreaterThan(0);
    expect(view.not_useful.length).toBeGreaterThan(0);
    const theirs = await api.orchestrator.getTokenUse(coordinator, "d30");
    expect(theirs.done.some((d) => d.compare.before)).toBe(true);
    // A task and a session list suggestions only.
    const session = await api.orchestrator.getTokenUse({ kind: "session", id: "use-coordinator-1" }, "all");
    expect(session.suggestions.length).toBeGreaterThan(0);
    expect([session.done, session.not_useful]).toEqual([[], []]);
  });

  it("moves a marked suggestion to its list, back again, and tells the feed (#3141)", async () => {
    const { api } = createMockApi();
    const seen: unknown[] = [];
    const snapshot = await api.orchestrator.getSnapshot();
    api.orchestrator.subscribe(snapshot.seq, (batch) => seen.push(...batch.filter((c) => c.kind === "token-use")));
    const read = () => api.orchestrator.getTokenUse(project, "d30");
    const row = (await read()).suggestions[0]!;
    const at = { rule: row.rule, key: row.key };
    const has = (rows: { rule: string; key: string }[]) => rows.some((r) => r.rule === at.rule && r.key === at.key);

    await api.orchestrator.markSuggestion(project, at.rule, at.key, "not_useful");
    expect([has((await read()).suggestions), has((await read()).not_useful)]).toEqual([false, true]);
    await api.orchestrator.markSuggestion(project, at.rule, at.key, "open");
    expect([has((await read()).suggestions), has((await read()).not_useful)]).toEqual([true, false]);
    await api.orchestrator.markSuggestion(project, at.rule, at.key, { done: today() });
    const done = (await read()).done.find((d) => d.rule === at.rule && d.key === at.key)!;
    expect(done).toMatchObject({ done_on: today(), still_occurs: false, compare: { before: null, after: null }, suggestion: row });
    expect(seen).toContainEqual(expect.objectContaining({ kind: "token-use", session: "", project: APP }));
    // Another project's and a coordinator's marks are their own.
    expect((await api.orchestrator.getTokenUse(coordinator, "d30")).done.some((d) => d.key === at.key && d.rule === at.rule)).toBe(false);
  });

  it("refuses a mark of a task, a day after today, an unknown rule and a viewer's (#3141)", async () => {
    const mock = createMockApi();
    const o = mock.api.orchestrator;
    const invalid = { code: "refused", reason: "invalid" };
    await expect(o.markSuggestion({ kind: "task", id: "use-task-1" }, "ci_fixes", "ci_fixes", "not_useful")).rejects.toMatchObject(invalid);
    await expect(o.markSuggestion(project, "ci_fixes", "ci_fixes", { done: today() + 1 })).rejects.toMatchObject(invalid);
    await expect(o.markSuggestion(project, "other" as never, "ci_fixes", "not_useful")).rejects.toMatchObject(invalid);
    for (const kind of ["project", "coordinator"] as const) {
      await expect(o.markSuggestion({ kind, id: "nobody" }, "ci_fixes", "ci_fixes", "not_useful")).rejects.toMatchObject({ code: "not_found" });
    }
    mock.control.setRole("viewer");
    await expect(o.markSuggestion(project, "ci_fixes", "ci_fixes", "not_useful")).rejects.toMatchObject({ code: "forbidden" });
  });

  it("a mark is sent and answered as the daemon's contract says (#3141)", async () => {
    const { api, transport, lastId } = await connected();
    const asked = api.markSuggestion(project, "ci_fixes", "ci_fixes", { done: 20_000 });
    expect(transport.sent.at(-1)).toMatchObject({ type: "mark_suggestion", subject: project, rule: "ci_fixes", key: "ci_fixes", state: { done: 20_000 } });
    transport.deliver({ id: lastId(), type: "suggestion_marked" });
    await expect(asked).resolves.toBeUndefined();
  });
});
