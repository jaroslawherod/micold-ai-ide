// #2284: an agent's pending confirmations on the real client over a fake socket, and on the mock.
import { ApiError, type PendingConfirmation } from "../../src/api";
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId } from "../../src/types";
import { FakeClock, FakeTransport } from "../fakes";

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  return { transport, api, lastId: () => transport.sent.at(-1)!.id as number };
}

const d1 = daemonId("d1");
const wire = { daemon: "d1", id: 7, operation: "stop_session", target: "fix login", requester: "main", expires_in_ms: 59000, self_targeted: false };

describe("RealOrchestratorApi confirmations (#2284)", () => {
  it("hands each list to the listeners, and the held list to a late one", async () => {
    const { api, transport } = await connected();
    const first: PendingConfirmation[][] = [];
    const off = api.onConfirmations((items) => first.push(items));
    transport.deliver({ type: "confirmations", items: [wire, { ...wire, id: 8, operation: "delete_worktree", unsaved_files: 2, unpushed_commits: 1, self_targeted: true }] });
    expect(first).toEqual([
      [
        { daemon: d1, id: 7, operation: "stop_session", target: "fix login", requester: "main", expiresInMs: 59000, selfTargeted: false, retained: false },
        { daemon: d1, id: 8, operation: "delete_worktree", target: "fix login", requester: "main", expiresInMs: 59000, selfTargeted: true, retained: false, unsavedFiles: 2, unpushedCommits: 1 },
      ],
    ]);
    const late: PendingConfirmation[][] = [];
    api.onConfirmations((items) => late.push(items));
    expect(late).toHaveLength(1);
    expect(late[0]).toHaveLength(2);
    off();
    transport.deliver({ type: "confirmations", items: [] });
    expect(first).toHaveLength(1);
    expect(late).toHaveLength(2);
  });

  it.each([
    [{ kind: "project_root" }, { kind: "project_root" }],
    [{ kind: "worktree", name: "default", dir_name: "w" }, { kind: "worktree", name: "default", dirName: "w" }],
  ])("maps the parent an adoption names (BUG-2600) %#", async (parent, mapped) => {
    const { api, transport } = await connected();
    const seen: PendingConfirmation[][] = [];
    api.onConfirmations((items) => seen.push(items));
    transport.deliver({ type: "confirmations", items: [{ ...wire, operation: "adopt_worktree", target: "Feat X", target_dir: "feat-x", parent }] });
    expect(seen.at(-1)).toEqual([
      { daemon: d1, id: 7, operation: "adopt_worktree", target: "Feat X", targetDir: "feat-x", parent: mapped, requester: "main", expiresInMs: 59000, selfTargeted: false, retained: false },
    ]);
  });

  it("maps what an issue write sends, in full (#2816)", async () => {
    const { api, transport } = await connected();
    const seen: PendingConfirmation[][] = [];
    api.onConfirmations((items) => seen.push(items));
    const issue = { repository: "octo/app", title: "Broken door", body: "It sticks" };
    transport.deliver({
      type: "confirmations",
      items: [
        { ...wire, operation: "create_issue", issue },
        { ...wire, id: 8, operation: "comment_on_issue", issue: { ...issue, number: 41 } },
      ],
    });
    expect(seen.at(-1)?.map((c) => c.issue)).toEqual([issue, { ...issue, number: 41 }]);
  });

  it("maps a retained prompt from the wire", async () => {
    const { api, transport } = await connected();
    const seen: PendingConfirmation[][] = [];
    api.onConfirmations((items) => seen.push(items));
    transport.deliver({ type: "confirmations", items: [{ ...wire, retained: true }] });
    expect(seen.at(-1)?.[0]?.retained).toBe(true);
  });

  it("drops the held list when the socket goes", async () => {
    const { api, transport } = await connected();
    const seen: PendingConfirmation[][] = [];
    api.onConfirmations((items) => seen.push(items));
    transport.deliver({ type: "confirmations", items: [wire] });
    transport.drop();
    expect(seen.at(-1)).toEqual([]);
  });

  it("answers a prompt, and fails on an answer that is not ok", async () => {
    const { api, transport, lastId } = await connected();
    const sent = api.answerConfirmation(d1, 7, true);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "answer_confirmation", daemon: "d1", prompt: 7, allow: true });
    transport.deliver({ id: lastId(), type: "ok" });
    await sent;
    const bad = api.answerConfirmation(d1, 7, false);
    transport.deliver({ id: lastId(), type: "plan_usage" });
    await expect(bad).rejects.toBeInstanceOf(ApiError);
  });
});

describe("the mock's confirmations (#2284)", () => {
  it("refuses an answer for a prompt that is not pending", async () => {
    const { api } = createMockApi();
    await expect(api.orchestrator.answerConfirmation(d1, 99, true)).rejects.toMatchObject({ code: "refused" });
  });
});
