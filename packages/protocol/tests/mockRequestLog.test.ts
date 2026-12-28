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
