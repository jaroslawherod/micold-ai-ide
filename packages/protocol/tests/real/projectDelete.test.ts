// #2277 M1 T010 (FR-003, FR-007, contracts/client-api.md *delete_project*): the real client and the
// mock answer `deleteProject` with the same list and the same refusals; a snapshot project carries
// its identity; the mock's registry follows its add and forget as the orchestrator's does.
import { ApiError, type RegistryProjectEntry } from "../../src/api";
import { createMockApi } from "../../src/mock";
import { daemonId } from "../../src/types";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

const D1 = daemonId("d1");
const GONE = "remote:github.com/acme/gone";
const wireRow = { identity: GONE, name: "gone", token_choice: "none", placements: [] };

async function connected(projects: unknown[] = []) {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects, locations: [], sessions: [] } });
  return { transport, api, snap: await snap, lastId: () => transport.sent.at(-1)!.id as number };
}

const reasonOf = async (p: Promise<unknown>) => p.then(() => "resolved", (e: unknown) => (e instanceof ApiError ? `${e.code}:${e.reason ?? ""}` : "other"));
const identities = (list: RegistryProjectEntry[]) => list.map((p) => p.identity);

describe("deleteProject on the real client (#2277)", () => {
  it("sends the identity and the confirmed credentials and reads the list back", async () => {
    const { api, transport, lastId } = await connected();
    const deleted = api.deleteProject(GONE, ["sole"]);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "delete_project", project: GONE, remove_credentials: ["sole"] });
    transport.deliver({ id: lastId(), type: "project_registry", projects: [{ ...wireRow, identity: "remote:github.com/acme/app", name: "app" }] });
    expect(identities(await deleted)).toEqual(["remote:github.com/acme/app"]);
  });

  it.each(["still_placed", "unknown_project", "credentials_changed"])("passes the %s refusal through", async (reason) => {
    const { api, transport, lastId } = await connected();
    const deleted = api.deleteProject(GONE, []);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason, message: reason });
    expect(await reasonOf(deleted)).toBe(`refused:${reason}`);
  });

  it("reads a snapshot project's identity, and none from an older orchestrator", async () => {
    const { snap } = await connected([
      { id: "d1:remote:github.com/acme/app", daemon_id: "d1", name: "app", identity: "remote:github.com/acme/app" },
      { id: "d1:old", daemon_id: "d1", name: "old" },
    ]);
    expect(snap.projects.map((p) => p.identity)).toEqual(["remote:github.com/acme/app", undefined]);
  });
});

describe("the mock registry follows the sidebar and deletes as the orchestrator does (#2277)", () => {
  it("places an added project, drops it when forgotten, and keeps one with settings placed nowhere", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    await o.addProject(D1, "/srv/tool");
    const id = await o.addProjectByUrl(D1, "https://github.com/acme/web");
    let list = await o.listProjectRegistry();
    expect(list.find((p) => p.identity === "local:/srv/tool")?.placements).toEqual([{ daemon: "d1", path: "/srv/tool" }]);
    expect(list.find((p) => p.identity === "remote:github.com/acme/web")?.placements).toEqual([{ daemon: "d1", path: "/clones/acme/web" }]);
    const snap = await o.getSnapshot();
    const tool = snap.projects.find((p) => p.identity === "local:/srv/tool")!;
    await o.forgetProject(D1, tool.id);
    list = await o.listProjectRegistry();
    expect(identities(list)).not.toContain("local:/srv/tool");

    await o.updateProject("remote:github.com/acme/web", { defaultBranch: "main" });
    await o.forgetProject(D1, id);
    list = await o.listProjectRegistry();
    expect(list.find((p) => p.identity === "remote:github.com/acme/web")?.placements).toEqual([]);
  });

  it("refuses as the orchestrator does and removes only the sole-use credentials", async () => {
    const { api } = createMockApi();
    const o = api.orchestrator;
    const placed = "remote:github.com/acme/placed";
    await o.updateProject(placed, { placements: [{ daemon: "d1", path: "/p" }] });
    await o.updateProject(GONE, { defaultBranch: "main" });
    const auth = { header: "Authorization", scheme: "Bearer" };
    await o.addUpstreamCredential({ name: "sole", url: "https://mcp.example.com/mcp", auth, value: "v1" });
    await o.addUpstreamCredential({ name: "shared", url: "https://mcp.example.com/mcp", auth, value: "v2" });
    await o.mapProjectUpstreams(GONE, ["sole", "shared"]);
    await o.mapProjectUpstreams("remote:github.com/acme/other", ["shared"]);

    expect(await reasonOf(o.deleteProject("remote:github.com/acme/none", []))).toBe("refused:unknown_project");
    expect(await reasonOf(o.deleteProject(placed, []))).toBe("refused:still_placed");
    expect(await reasonOf(o.deleteProject(GONE, []))).toBe("refused:credentials_changed");
    expect(await reasonOf(o.deleteProject(GONE, ["sole", "shared"]))).toBe("refused:credentials_changed");
    const list = await o.deleteProject(GONE, ["sole"]);
    expect(identities(list)).not.toContain(GONE);
    expect((await o.listUpstreamCredentials()).map((u) => u.name)).toEqual(["shared"]);
  });

  it("refuses a non-owner", async () => {
    const mock = createMockApi();
    mock.control.setOwner(false);
    expect(await reasonOf(mock.api.orchestrator.deleteProject(GONE, []))).toBe("forbidden:");
  });
});
