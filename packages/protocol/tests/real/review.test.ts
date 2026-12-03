// #2061 M5e2: `getReview` and `editReview` on the real client, over a fake socket (contracts/review-ws.md).
import { ApiError, type ReviewEdit } from "../../src/api";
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
  return { transport, api, lastId };
}

const d1 = daemonId("d1");
const p1 = projectId("d1:p1");
const loc = locationId("d1:p1#fix");
const wire = { id: "7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b", path: "b.rs", side: "old", start: 3, end: 4, quote: ["a", "b"], text: "why?", status: "answered", reply: "no", pr: 12 };

describe("RealOrchestratorApi review (#2061 M5e2)", () => {
  it("reads a location's comments and decodes the optional fields", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getReview(d1, p1, loc);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "get_review", daemon: "d1", project: "d1:p1", location: "d1:p1#fix" });
    transport.deliver({ id: lastId(), type: "review", sending: true, comments: [wire, { ...wire, id: "2", status: "draft", reply: undefined, pr: undefined }], marks: [{ path: "b.rs", current: false }, { path: "c.rs", pr: 12 }] });
    expect(await read).toEqual({
      sending: true,
      marks: [{ path: "b.rs", current: false }, { path: "c.rs", pr: 12 }],
      comments: [wire, { id: "2", path: "b.rs", side: "old", start: 3, end: 4, quote: ["a", "b"], text: "why?", status: "draft" }],
    });
  });

  it("sends each edit as the daemon names it and answers with the entry read after it", async () => {
    const { api, transport, lastId } = await connected();
    const edits: ReviewEdit[] = [
      { kind: "add", path: "b.rs", side: "new", start: 1, end: 1, quote: ["x"], text: "t" },
      { kind: "set_text", id: wire.id, text: "t2" },
      { kind: "delete", id: wire.id },
      { kind: "clear_sent" },
      { kind: "discard_pending", pr: 12 },
      { kind: "mark", id: wire.id, outcome: "answered", note: "n" },
    ];
    for (const edit of edits) {
      const done = api.editReview(d1, p1, loc, edit);
      expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "edit_review", daemon: "d1", project: "d1:p1", location: "d1:p1#fix", edit });
      transport.deliver({ id: lastId(), type: "review", sending: false, comments: [], marks: [] });
      expect(await done).toEqual({ comments: [], sending: false, marks: [] });
    }
  });

  it("marks a file reviewed and sends the drafts, each answered with the entry (#2061 M5e3)", async () => {
    const { api, transport, lastId } = await connected();
    const marked = api.setReviewed(d1, p1, loc, "b.rs", true);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "set_reviewed", daemon: "d1", project: "d1:p1", location: "d1:p1#fix", path: "b.rs", reviewed: true });
    transport.deliver({ id: lastId(), type: "review", sending: false, comments: [], marks: [{ path: "b.rs", current: true }] });
    expect((await marked).marks).toEqual([{ path: "b.rs", current: true }]);
    const sent = api.sendReview(d1, p1, loc);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "send_review", daemon: "d1", project: "d1:p1", location: "d1:p1#fix" });
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "not_changed", message: "x" });
    await expect(sent).rejects.toEqual(new ApiError("refused", "not_changed"));
  });

  it("lists a pull request's files and marks one reviewed on the pull request (#2061 M5e5)", async () => {
    const { api, transport, lastId } = await connected();
    const listed = api.listPrChanges(d1, p1, 30);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "list_pr_changes", daemon: "d1", project: "d1:p1", pr: 30 });
    const row = { path: "b.rs", status: "renamed", untracked: false, added: 1, removed: 0, binary: false, large: false };
    transport.deliver({ id: lastId(), type: "pr_change_list", files: [{ ...row, from: "a.rs" }, { ...row, path: "c.rs", status: "added" }], total: 3, omitted: 1 });
    expect(await listed).toEqual({ files: [{ ...row, from: "a.rs" }, { ...row, path: "c.rs", status: "added" }], total: 3, omitted: 1 });
    const marked = api.setReviewed(d1, p1, loc, "b.rs", true, 30);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "set_reviewed", daemon: "d1", project: "d1:p1", location: "d1:p1#fix", path: "b.rs", reviewed: true, pr: 30 });
    transport.deliver({ id: lastId(), type: "review", sending: false, comments: [], marks: [{ path: "b.rs", pr: 30, current: true }] });
    expect((await marked).marks).toEqual([{ path: "b.rs", pr: 30, current: true }]);
    const off = api.listPrChanges(d1, p1, 30);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "github_disabled", message: "x" });
    await expect(off).rejects.toEqual(new ApiError("refused", "github_disabled"));
    const wrong = api.listPrChanges(d1, p1, 30);
    transport.deliver({ id: lastId(), type: "review", sending: false, comments: [], marks: [] });
    await expect(wrong).rejects.toEqual(new ApiError("internal"));
  });

  it("reads a pull request's file diff with its head, anchors a comment on it and sends the pull request's drafts (#2061 M5e6b)", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.prFileDiff(d1, p1, loc, 30, "b.rs", { forceLarge: true });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "pr_file_diff", daemon: "d1", project: "d1:p1", location: "d1:p1#fix", pr: 30, path: "b.rs", force_large: true });
    const head = "ab".repeat(20);
    const hunk = { old_start: 1, old_len: 1, new_start: 1, new_len: 2, section: "", old_no_newline: false, new_no_newline: false, lines: [{ kind: "context", old: 1, new: 1, text: "a" }, { kind: "added", new: 2, text: "b" }] };
    transport.deliver({ id: lastId(), type: "pr_file_diff", diff: { kind: "text", hunks: [hunk] }, pr: { number: 30, title: "Parity", head_branch: "spike", state: "open", head_commit: head } });
    const got = await read;
    expect(got.pr).toEqual({ number: 30, title: "Parity", headBranch: "spike", state: "open", headCommit: head });
    expect(got.diff).toEqual({ kind: "text", hunks: [{ oldStart: 1, oldLen: 1, newStart: 1, newLen: 2, section: "", oldNoNewline: false, newNoNewline: false, lines: [{ kind: "context", old: 1, new: 1, text: "a" }, { kind: "added", new: 2, text: "b" }] }] });

    const plain = api.prFileDiff(d1, p1, loc, 30, "b.rs");
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "pr_file_diff", daemon: "d1", project: "d1:p1", location: "d1:p1#fix", pr: 30, path: "b.rs" });
    transport.deliver({ id: lastId(), type: "pr_file_diff", diff: { kind: "binary" }, pr: { number: 30, title: "Parity", head_branch: "spike", state: "draft", head_commit: head } });
    expect((await plain).diff).toEqual({ kind: "binary" });

    const added = api.editReview(d1, p1, loc, { kind: "add", path: "b.rs", side: "new", start: 2, end: 2, quote: ["b"], text: "why?", pr: { number: 30, headBranch: "spike", headCommit: head } });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "edit_review", daemon: "d1", project: "d1:p1", location: "d1:p1#fix", edit: { kind: "add", path: "b.rs", side: "new", start: 2, end: 2, quote: ["b"], text: "why?", pr: { number: 30, head_branch: "spike", head_commit: head } } });
    transport.deliver({ id: lastId(), type: "review", sending: false, comments: [{ ...wire, status: "draft", reply: undefined, pr: 30 }], marks: [] });
    expect((await added).comments[0]!.pr).toBe(30);

    const sent = api.sendReview(d1, p1, loc, 30);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "send_review", daemon: "d1", project: "d1:p1", location: "d1:p1#fix", pr: 30 });
    transport.deliver({ id: lastId(), type: "review", sending: false, comments: [], marks: [] });
    await sent;
    const tree = api.sendReview(d1, p1, loc);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "send_review", daemon: "d1", project: "d1:p1", location: "d1:p1#fix" });
    transport.deliver({ id: lastId(), type: "review", sending: false, comments: [], marks: [] });
    await tree;

    const moved = api.prFileDiff(d1, p1, loc, 30, "b.rs");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "pr_moved", message: "x" });
    await expect(moved).rejects.toEqual(new ApiError("refused", "pr_moved"));
    const wrong = api.prFileDiff(d1, p1, loc, 30, "b.rs");
    transport.deliver({ id: lastId(), type: "file_diff", diff: { kind: "binary" } });
    await expect(wrong).rejects.toEqual(new ApiError("internal"));
  });

  it("rejects a refused edit with the daemon's reason", async () => {
    const { api, transport, lastId } = await connected();
    const done = api.editReview(d1, p1, loc, { kind: "delete", id: "x" });
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "invalid_input", message: "x" });
    await expect(done).rejects.toEqual(new ApiError("refused", "invalid_input"));
  });
});
