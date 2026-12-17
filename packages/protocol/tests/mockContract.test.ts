// #2121: the mock's fixtures keep the shape of the real API contract. Each fixture is encoded as the
// daemon's wire reply (typed by the generated contract, so a field the contract drops or renames fails
// the typecheck), decoded by the real client, and must come out equal to what the mock returns.
import type { UserRow as WireUserRow, ChangedFile as WireChangedFile, FileDiff as WireFileDiff, Hunk as WireHunk } from "../src/generated/client-api";
import type { FileDiff, Hunk } from "../src/api";
import { createMockApi } from "../src/mock";
import { buildFixture, mockChanges, mockDiff, mockPrChanges } from "../src/mock/fixture";
import { RealOrchestratorApi } from "../src/real/RealOrchestratorApi";
import { daemonId, locationId, projectId } from "../src/types";
import { FakeClock, FakeTransport } from "./fakes";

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

  it("the invites list decodes to the mock's list (#1953 FR-002)", async () => {
    const { api, transport, lastId } = await connected();
    const mockApi = createMockApi().api.orchestrator;
    await mockApi.createInvite({ role: "viewer", email: "a@example.com" });
    await mockApi.createInvite({ role: "operator" });
    const mock = await mockApi.listInvites();
    const rows = mock.map((i) => ({
      id: i.id,
      role: i.role,
      email: i.email,
      created_by: i.createdBy,
      created_at: i.createdAt,
      expires_at: i.expiresAt,
      redeemed: i.redeemed,
      expired: i.expired,
    }));
    const listing = api.listInvites();
    transport.deliver({ id: lastId(), type: "invites", rows });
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
