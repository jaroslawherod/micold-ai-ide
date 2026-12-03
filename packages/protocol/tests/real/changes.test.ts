// #2098 T018: `listChanges` and `fileDiff` on the real client, over a fake socket (contracts/changes-ws.md).
import { ApiError } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId, locationId, projectId } from "../../src/types";
import { FakeClock, FakeTransport } from "../fakes";

async function connected() {
  const transport = new FakeTransport();
  const clock = new FakeClock();
  const api = new RealOrchestratorApi(transport, clock, { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  const lastId = () => transport.sent.at(-1)!.id as number;
  return { transport, clock, api, lastId };
}

const d1 = daemonId("d1");
const p1 = projectId("d1:p1");
const loc = locationId("d1:p1#fix");

describe("RealOrchestratorApi changes (#2098)", () => {
  it("lists a location's changes and decodes the header and rows", async () => {
    const { api, transport, lastId } = await connected();
    const listing = api.listChanges(d1, p1, loc);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "list_changes", daemon: "d1", project: "d1:p1", location: "d1:p1#fix" });
    transport.deliver({
      id: lastId(),
      type: "change_list",
      branch: "fix",
      base: { kind: "merge_base", branch: "main" },
      ahead: 2,
      behind: 1,
      files: [
        { path: "b.rs", from: "a.rs", status: "renamed", untracked: false, added: 1, removed: 1, binary: false, large: false },
        { path: "c.png", status: "added", untracked: true, added: 0, removed: 0, binary: true, large: false },
      ],
      total: 5,
      omitted: 3,
    });
    await expect(listing).resolves.toEqual({
      branch: "fix",
      base: { kind: "merge_base", branch: "main" },
      ahead: 2,
      behind: 1,
      files: [
        { path: "b.rs", from: "a.rs", status: "renamed", untracked: false, added: 1, removed: 1, binary: false, large: false },
        { path: "c.png", status: "added", untracked: true, added: 0, removed: 0, binary: true, large: false },
      ],
      total: 5,
      omitted: 3,
    });
  });

  it("leaves absent header fields absent", async () => {
    const { api, transport, lastId } = await connected();
    const listing = api.listChanges(d1, p1, loc);
    transport.deliver({ id: lastId(), type: "change_list", base: { kind: "head" }, files: [], total: 0, omitted: 0 });
    const got = await listing;
    expect(got).toEqual({ base: { kind: "head" }, files: [], total: 0, omitted: 0 });
    expect(got).not.toHaveProperty("branch");
    expect(got).not.toHaveProperty("ahead");
  });

  it("sends a diff request with the old path and force_large only when given", async () => {
    const { api, transport, lastId } = await connected();
    void api.fileDiff(d1, p1, loc, { path: "b.rs" }).catch(() => undefined);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "file_diff", daemon: "d1", project: "d1:p1", location: "d1:p1#fix", path: "b.rs" });
    void api.fileDiff(d1, p1, loc, { path: "b.rs", from: "a.rs" }, { forceLarge: true }).catch(() => undefined);
    expect(transport.sent.at(-1)).toMatchObject({ type: "file_diff", from: "a.rs", force_large: true });
  });

  it("decodes a text diff into camelCase hunks", async () => {
    const { api, transport, lastId } = await connected();
    const diff = api.fileDiff(d1, p1, loc, { path: "b.rs" });
    transport.deliver({
      id: lastId(),
      type: "file_diff",
      diff: {
        kind: "text",
        hunks: [
          {
            old_start: 1,
            old_len: 2,
            new_start: 1,
            new_len: 2,
            section: "fn a()",
            lines: [
              { kind: "context", old: 1, new: 1, text: "x" },
              { kind: "removed", old: 2, text: "y" },
              { kind: "added", new: 2, text: "z" },
            ],
            old_no_newline: true,
            new_no_newline: false,
          },
        ],
      },
    });
    await expect(diff).resolves.toEqual({
      kind: "text",
      hunks: [
        {
          oldStart: 1,
          oldLen: 2,
          newStart: 1,
          newLen: 2,
          section: "fn a()",
          lines: [
            { kind: "context", old: 1, new: 1, text: "x" },
            { kind: "removed", old: 2, text: "y" },
            { kind: "added", new: 2, text: "z" },
          ],
          oldNoNewline: true,
          newNoNewline: false,
        },
      ],
    });
  });

  it.each([{ kind: "binary" }, { kind: "not_utf8" }, { kind: "mode_only" }, { kind: "too_large", added: 9, removed: 4 }])("passes the %j diff through", async (diff) => {
    const { api, transport, lastId } = await connected();
    const got = api.fileDiff(d1, p1, loc, { path: "f" });
    transport.deliver({ id: lastId(), type: "file_diff", diff });
    await expect(got).resolves.toEqual(diff);
  });

  it("types each refusal and a wrong answer", async () => {
    const { api, transport, lastId } = await connected();
    const gone = api.listChanges(d1, p1, loc);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "worktree_dir_gone", message: "x" });
    await expect(gone).rejects.toEqual(new ApiError("refused", "worktree_dir_gone"));
    const offline = api.listChanges(d1, p1, loc);
    transport.deliver({ id: lastId(), type: "error", code: "daemon_unreachable", message: "x" });
    await expect(offline).rejects.toMatchObject({ code: "daemon_unreachable" });
    const unknown = api.fileDiff(d1, p1, loc, { path: "f" });
    transport.deliver({ id: lastId(), type: "error", code: "not_found", message: "x" });
    await expect(unknown).rejects.toMatchObject({ code: "not_found" });
    const odd = api.listChanges(d1, p1, loc);
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(odd).rejects.toMatchObject({ code: "internal" });
  });

  it("waits past the usual deadline for a read", async () => {
    const { api, transport, clock, lastId } = await connected();
    const listing = api.listChanges(d1, p1, loc);
    clock.advance(15_000);
    transport.deliver({ id: lastId(), type: "change_list", base: { kind: "head" }, files: [], total: 0, omitted: 0 });
    await expect(listing).resolves.toMatchObject({ total: 0 });
  });
});
