// #3109 (FR-006, FR-014): the mock tells which orchestrator requests were sent, so a test sees that a section
// of Settings asks for nothing before its tab is opened.
import { createMockApi } from "../src/mock";

describe("control.requestLog", () => {
  it("names the requests since the last look, in order, and starts over", async () => {
    const { api, control } = createMockApi();
    expect(control.requestLog()).toEqual([]);
    await api.orchestrator.listGithubTokens();
    await api.orchestrator.listUsers();
    await api.orchestrator.listGithubTokens();
    expect(control.requestLog()).toEqual(["listGithubTokens", "listUsers", "listGithubTokens"]);
    expect(control.requestLog()).toEqual([]);
  });

  it("names a request that is refused, and no subscription", async () => {
    const { api, control } = createMockApi();
    control.setOwner(false);
    api.orchestrator.subscribe(0, () => undefined)();
    await expect(api.orchestrator.listUsers()).rejects.toMatchObject({ code: "forbidden" });
    expect(control.requestLog()).toEqual(["listUsers"]);
  });

  it("leaves jest.spyOn working: a spy sees the call, the log too, and a stubbed answer is given", async () => {
    const { api, control } = createMockApi();
    const spy = jest.spyOn(api.orchestrator, "listUsers");
    expect((await api.orchestrator.listUsers()).length).toBeGreaterThan(0);
    expect(spy).toHaveBeenCalledTimes(1);
    expect(control.requestLog()).toEqual(["listUsers"]);
    spy.mockResolvedValueOnce([]);
    expect(await api.orchestrator.listUsers()).toEqual([]);
  });
});

describe("control.holdRequests", () => {
  const soon = () => new Promise((resolve) => setTimeout(resolve, 0));

  it("holds back the answers of the named requests until they are released, and no other", async () => {
    const { api, control } = createMockApi();
    control.holdRequests(["listUsers"]);
    const landed: string[] = [];
    const users = api.orchestrator.listUsers().then((list) => (landed.push("users"), list));
    void api.orchestrator.listGithubTokens().then(() => landed.push("tokens"));
    await soon();
    expect(landed).toEqual(["tokens"]);
    expect(control.requestLog()).toEqual(["listUsers", "listGithubTokens"]);
    control.releaseRequests();
    expect((await users).length).toBeGreaterThan(0);
    // Released, the next one is answered at once.
    expect((await api.orchestrator.listUsers()).length).toBeGreaterThan(0);
  });

  it("holds a refusal too", async () => {
    const { api, control } = createMockApi();
    control.setOwner(false);
    control.holdRequests(["listUsers"]);
    const refused = api.orchestrator.listUsers();
    await soon();
    control.releaseRequests();
    await expect(refused).rejects.toMatchObject({ code: "forbidden" });
  });

  it("leaves jest.spyOn working", async () => {
    const { api, control } = createMockApi();
    const spy = jest.spyOn(api.orchestrator, "listUsers");
    control.holdRequests(["listUsers"]);
    const users = api.orchestrator.listUsers();
    expect(spy).toHaveBeenCalledTimes(1);
    control.releaseRequests();
    expect((await users).length).toBeGreaterThan(0);
  });
});
