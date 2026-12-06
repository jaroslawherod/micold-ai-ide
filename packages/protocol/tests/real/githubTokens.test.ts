// #2126 T004: the orchestrator's named GitHub tokens on the real client and the mock (contracts/client-api.md).
// #2175 M16: and its upstream credentials for the MCP relay (a value goes out and never comes back).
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

const upstreamRow = { name: "metrics", url: "https://mcp.example.com/mcp", auth: { header: "Authorization", scheme: "Bearer" }, saved: true, mapped_projects: ["remote:github.com/acme-org/app"] };
const upstreamEntry = { name: "metrics", url: "https://mcp.example.com/mcp", auth: { header: "Authorization", scheme: "Bearer" }, saved: true, mappedProjects: ["remote:github.com/acme-org/app"] };

describe("RealOrchestratorApi upstream credentials (#2175)", () => {
  it("lists, adds, replaces, maps and removes, reading names and shapes only", async () => {
    const { api, transport, lastId } = await connected();
    const list = api.listUpstreamCredentials();
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "list_upstream_credentials" });
    transport.deliver({ id: lastId(), type: "upstream_credential_list", upstreams: [upstreamRow, { ...upstreamRow, name: "b", auth: { header: "X-Api-Key" }, saved: false, mapped_projects: [] }] });
    expect(await list).toEqual([upstreamEntry, { ...upstreamEntry, name: "b", auth: { header: "X-Api-Key", scheme: null }, saved: false, mappedProjects: [] }]);

    const added = api.addUpstreamCredential({ name: "metrics", url: "https://mcp.example.com/mcp", auth: { header: "Authorization", scheme: "Bearer" }, value: "secret-1" });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "add_upstream_credential", name: "metrics", url: "https://mcp.example.com/mcp", auth: { header: "Authorization", scheme: "Bearer" }, value: "secret-1" });
    transport.deliver({ id: lastId(), type: "upstream_credential_list", upstreams: [upstreamRow] });
    expect(await added).toEqual([upstreamEntry]);

    const replaced = api.replaceUpstreamCredential("metrics", { value: "secret-2" });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "replace_upstream_credential", name: "metrics", value: "secret-2" });
    transport.deliver({ id: lastId(), type: "upstream_credential_list", upstreams: [upstreamRow] });
    expect(await replaced).toEqual([upstreamEntry]);

    const mapped = api.mapProjectUpstreams("remote:github.com/acme-org/app", ["metrics"]);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "map_project_upstreams", project: "remote:github.com/acme-org/app", names: ["metrics"] });
    transport.deliver({ id: lastId(), type: "upstream_credential_list", upstreams: [upstreamRow] });
    expect(await mapped).toEqual([upstreamEntry]);

    const removed = api.removeUpstreamCredential("metrics");
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "remove_upstream_credential", name: "metrics" });
    transport.deliver({ id: lastId(), type: "upstream_credential_list", upstreams: [] });
    expect(await removed).toEqual([]);
  });

  it("passes the refusals through as their codes", async () => {
    const { api, transport, lastId } = await connected();
    for (const code of ["upstream_name_taken", "invalid_upstream_url", "forbidden"] as const) {
      const pending = api.addUpstreamCredential({ name: "a", url: "u", auth: { header: "h", scheme: null }, value: "v" });
      transport.deliver({ id: lastId(), type: "error", code, message: "x" });
      await expect(pending).rejects.toEqual(new ApiError(code));
    }
  });
});

describe("mock upstream credentials (#2175)", () => {
  it("adds, refuses bad input and a duplicate, maps a project, replaces and removes", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    const auth = { header: "Authorization", scheme: "Bearer" };
    expect(await o.listUpstreamCredentials()).toEqual([]);
    const [metrics] = await o.addUpstreamCredential({ name: "metrics", url: "https://mcp.example.com/mcp", auth, value: "v1" });
    expect(metrics).toMatchObject({ name: "metrics", saved: true, mappedProjects: [] });
    await expect(o.addUpstreamCredential({ name: "metrics", url: "https://mcp.example.com/mcp", auth, value: "v1" })).rejects.toEqual(new ApiError("upstream_name_taken"));
    await expect(o.addUpstreamCredential({ name: "a b", url: "https://x.example", auth, value: "v" })).rejects.toEqual(new ApiError("invalid_upstream_name"));
    await expect(o.addUpstreamCredential({ name: "b", url: "http://example.com", auth, value: "v" })).rejects.toEqual(new ApiError("invalid_upstream_url"));
    await expect(o.addUpstreamCredential({ name: "b", url: "https://x.example", auth: { header: "a b", scheme: null }, value: "v" })).rejects.toEqual(new ApiError("invalid_upstream_auth"));
    await expect(o.addUpstreamCredential({ name: "b", url: "https://x.example", auth, value: "a b" })).rejects.toEqual(new ApiError("invalid_upstream_value"));
    const project = "remote:github.com/acme-org/app";
    expect((await o.mapProjectUpstreams(project, ["metrics"]))[0]!.mappedProjects).toEqual([project]);
    expect((await o.replaceUpstreamCredential("metrics", { url: "https://mcp.example.com/v2" }))[0]!.url).toBe("https://mcp.example.com/v2");
    expect(await o.removeUpstreamCredential("metrics")).toEqual([]);
    await expect(o.removeUpstreamCredential("metrics")).rejects.toEqual(new ApiError("not_found"));
  });
});
