// #2061 M6a2: a project's setup command and its runs on the real client, over a fake socket (contracts/setup-ws.md).
import { ApiError, type SetupEvent } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId, locationId, projectId } from "../../src/types";
import { FakeClock, FakeTransport } from "../fakes";

const snapshot = {
  epoch: 7,
  seq: 1,
  daemons: [],
  projects: [],
  locations: [],
  sessions: [],
};

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), {
    random: () => 1,
  });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot });
  await snap;
  return { transport, api, lastId: () => transport.sent.at(-1)!.id as number };
}

const d1 = daemonId("d1");
const p1 = projectId("d1:p1");
const where = { daemon: d1, project: p1, location: locationId("d1:p1#wt") };
const wireRun = {
  id: 4,
  command: "mise install",
  state: "running",
  started_at: 100,
  output_lines: 1,
};

describe("RealOrchestratorApi setup (#2061 M6a2)", () => {
  it("reads, sets and clears a project's setup command", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getProjectSetup(d1, p1);
    expect(transport.sent.at(-1)).toEqual({
      id: lastId(),
      type: "get_project_setup",
      daemon: "d1",
      project: "d1:p1",
    });
    transport.deliver({ id: lastId(), type: "project_setup" });
    expect(await read).toBeNull();
    const set = api.setProjectSetup(d1, p1, "mise install");
    expect(transport.sent.at(-1)).toEqual({
      id: lastId(),
      type: "set_project_setup",
      daemon: "d1",
      project: "d1:p1",
      command: "mise install",
    });
    transport.deliver({
      id: lastId(),
      type: "project_setup",
      command: "mise install",
    });
    expect(await set).toBe("mise install");
    const cleared = api.setProjectSetup(d1, p1, null);
    expect(transport.sent.at(-1)).toEqual({
      id: lastId(),
      type: "set_project_setup",
      daemon: "d1",
      project: "d1:p1",
    });
    transport.deliver({ id: lastId(), type: "project_setup" });
    expect(await cleared).toBeNull();
  });

  it("runs and stops at a location, and passes a refusal's reason through", async () => {
    const { api, transport, lastId } = await connected();
    const run = api.runSetup(where);
    expect(transport.sent.at(-1)).toEqual({
      id: lastId(),
      type: "run_setup",
      daemon: "d1",
      project: "d1:p1",
      location: "d1:p1#wt",
    });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(run).resolves.toBeUndefined();
    const busy = api.runSetup(where);
    transport.deliver({
      id: lastId(),
      type: "error",
      code: "refused",
      reason: "busy",
      message: "x",
    });
    await expect(busy).rejects.toEqual(new ApiError("refused", "busy"));
    const stop = api.stopSetup(where);
    expect(transport.sent.at(-1)).toMatchObject({
      type: "stop_setup",
      location: "d1:p1#wt",
    });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(stop).resolves.toBeUndefined();
  });

  it("follows a location: the opening state, then changes and output for that location only", async () => {
    const { api, transport, lastId } = await connected();
    const events: SetupEvent[] = [];
    const handle = api.openSetup(where);
    handle.onEvent((e) => events.push(e));
    expect(transport.sent.at(-1)).toEqual({
      id: lastId(),
      type: "open_setup",
      daemon: "d1",
      project: "d1:p1",
      location: "d1:p1#wt",
    });
    transport.deliver({
      id: lastId(),
      type: "setup_opened",
      location: "d1:p1#wt",
      run: wireRun,
      first_line: 0,
      lines: ["$ mise install"],
      dropped: 0,
    });
    transport.deliver({
      type: "setup_output",
      location: "d1:p1#wt",
      run: 4,
      first_line: 1,
      lines: ["done"],
      dropped: 0,
    });
    transport.deliver({
      type: "setup_output",
      location: "d1:p1#other",
      run: 9,
      first_line: 0,
      lines: ["not ours"],
      dropped: 0,
    });
    transport.deliver({
      type: "setup_changed",
      location: "d1:p1#wt",
      run: {
        ...wireRun,
        state: "succeeded",
        reason: "Exited with status 0.",
        ended_at: 107,
        output_lines: 3,
      },
    });
    transport.deliver({ type: "setup_changed", location: "d1:p1#wt" });
    expect(events).toEqual([
      {
        type: "opened",
        run: {
          id: 4,
          command: "mise install",
          state: "running",
          startedAt: 100,
          outputLines: 1,
        },
        firstLine: 0,
        lines: ["$ mise install"],
        dropped: 0,
      },
      { type: "output", run: 4, firstLine: 1, lines: ["done"], dropped: 0 },
      {
        type: "changed",
        run: {
          id: 4,
          command: "mise install",
          state: "succeeded",
          reason: "Exited with status 0.",
          startedAt: 100,
          endedAt: 107,
          outputLines: 3,
        },
      },
      { type: "changed", run: null },
    ]);
    handle.close();
    expect(transport.sent.at(-1)).toEqual({
      id: lastId(),
      type: "close_setup",
      location: "d1:p1#wt",
    });
    transport.deliver({
      type: "setup_output",
      location: "d1:p1#wt",
      run: 4,
      first_line: 3,
      lines: ["late"],
      dropped: 0,
    });
    expect(events).toHaveLength(4);
  });

  it("maps the relay's reset to disconnected so the follower opens again", async () => {
    const { api, transport } = await connected();
    const events: SetupEvent[] = [];
    api.openSetup(where).onEvent((e) => events.push(e));
    transport.deliver({ type: "setup_reset", location: "d1:p1#wt" });
    expect(events).toEqual([{ type: "disconnected" }]);
  });

  it("reports a refused open", async () => {
    const { api, transport, lastId } = await connected();
    const refused: SetupEvent[] = [];
    api.openSetup(where).onEvent((e) => refused.push(e));
    transport.deliver({
      id: lastId(),
      type: "error",
      code: "not_found",
      message: "x",
    });
    expect(refused).toEqual([{ type: "refused", code: "not_found" }]);
  });
});
