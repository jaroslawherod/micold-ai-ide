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
    transport.deliver({ id: lastId(), type: "review", sending: true, comments: [wire, { ...wire, id: "2", status: "draft", reply: undefined, pr: undefined }] });
    expect(await read).toEqual({
      sending: true,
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
      transport.deliver({ id: lastId(), type: "review", sending: false, comments: [] });
      expect(await done).toEqual({ comments: [], sending: false });
    }
  });

  it("rejects a refused edit with the daemon's reason", async () => {
    const { api, transport, lastId } = await connected();
    const done = api.editReview(d1, p1, loc, { kind: "delete", id: "x" });
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "invalid_input", message: "x" });
    await expect(done).rejects.toEqual(new ApiError("refused", "invalid_input"));
  });
});
