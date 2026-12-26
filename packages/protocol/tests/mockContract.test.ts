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
});
