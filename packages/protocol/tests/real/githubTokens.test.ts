// #2126 T004: the orchestrator's named GitHub tokens on the real client and the mock (contracts/client-api.md).
import { ApiError } from "../../src/api";
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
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

const row = { id: "t1", name: "acme", owner: "acme-org", saved: true, mapped_projects: ["remote:github.com/acme-org/app"] };
const entry = { id: "t1", name: "acme", owner: "acme-org", saved: true, mappedProjects: ["remote:github.com/acme-org/app"] };

describe("RealOrchestratorApi GitHub tokens (#2126)", () => {
  it("lists, adds and replaces tokens, reading names and owners only", async () => {
    const { api, transport, lastId } = await connected();
    const list = api.listGithubTokens();
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "list_github_tokens" });
    transport.deliver({ id: lastId(), type: "github_token_list", tokens: [row, { id: "t2", name: "b", saved: false, mapped_projects: [] }] });
    expect(await list).toEqual([entry, { id: "t2", name: "b", owner: null, saved: false, mappedProjects: [] }]);
    const added = api.addGithubToken("acme", "github_pat_x", "acme-org");
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "add_github_token", name: "acme", value: "github_pat_x", owner: "acme-org" });
    transport.deliver({ id: lastId(), type: "github_token_list", tokens: [row] });
    expect(await added).toEqual([entry]);
    const replaced = api.replaceGithubToken("t1", "github_pat_y", null);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "replace_github_token", token: "t1", value: "github_pat_y" });
    transport.deliver({ id: lastId(), type: "github_token_list", tokens: [row] });
    expect(await replaced).toEqual([entry]);
  });

  it("asks to confirm a removal that leaves projects without a token", async () => {
    const { api, transport, lastId } = await connected();
    const asked = api.removeGithubToken("t1", false);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "remove_github_token", token: "t1", confirm: false });
    transport.deliver({ id: lastId(), type: "confirm_required", projects: ["remote:github.com/acme-org/app"] });
    expect(await asked).toEqual({ kind: "confirm", projects: ["remote:github.com/acme-org/app"] });
    const removed = api.removeGithubToken("t1", true);
    transport.deliver({ id: lastId(), type: "github_token_list", tokens: [] });
    expect(await removed).toEqual({ kind: "removed", tokens: [] });
  });

  it("passes duplicate_name and forbidden through as their codes", async () => {
    const { api, transport, lastId } = await connected();
    const dup = api.addGithubToken("acme", "v", null);
    transport.deliver({ id: lastId(), type: "error", code: "duplicate_name", message: "x" });
    await expect(dup).rejects.toEqual(new ApiError("duplicate_name"));
    const forbidden = api.addGithubToken("b", "v", null);
    transport.deliver({ id: lastId(), type: "error", code: "forbidden", message: "x" });
    await expect(forbidden).rejects.toEqual(new ApiError("forbidden"));
  });
});

describe("mock GitHub tokens (#2126)", () => {
  it("adds, refuses a duplicate or blank value, replaces and removes", async () => {
    const { api } = createMockApi();
    expect(await api.orchestrator.listGithubTokens()).toEqual([]);
    const [acme] = await api.orchestrator.addGithubToken("acme", "github_pat_x", "acme-org");
    expect(acme).toMatchObject({ name: "acme", owner: "acme-org", saved: true, mappedProjects: [] });
    await expect(api.orchestrator.addGithubToken("acme", "v", null)).rejects.toEqual(new ApiError("duplicate_name"));
    await expect(api.orchestrator.addGithubToken("b", " ", null)).rejects.toEqual(new ApiError("invalid_token"));
    expect(await api.orchestrator.replaceGithubToken(acme!.id, "v2", null)).toEqual([{ ...acme, owner: null }]);
    expect(await api.orchestrator.removeGithubToken(acme!.id, false)).toEqual({ kind: "removed", tokens: [] });
  });
});
