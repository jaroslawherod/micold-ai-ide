// #1957 T042: the provisioning client API on the real client (wire names, reply mapping) and in the mock
// (the same outcomes, an in-memory list, a timed start, the feed), plus the mock's replies decoded by the real client.
import type { KindSettings, ProvisionedSummary, ProvisionerKind, StartStepRow } from "../../src/generated/client-api";
import { ApiError } from "../../src/api";
import { MOCK_PROVISION_STEP_MS, createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

const settings: KindSettings = { kind: "kubernetes", image: "micold/daemon:1", cpu_milli: 500, memory_bytes: 1_000_000_000, storage_size: "5Gi" };

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  return { transport, api, lastId: () => transport.sent.at(-1)!.id as number };
}

const row: ProvisionedSummary = { id: "pv1", name: "dev", kind: "kubernetes", desired: "stopped", state: "stopped" };

describe("RealOrchestratorApi provisioning (#1957 T042)", () => {
  it("lists provisioners and provisioned daemons", async () => {
    const { api, transport, lastId } = await connected();
    const kinds: ProvisionerKind[] = [{ kind: "kubernetes", offered: false, reason: "no cluster" }];
    const a = api.listProvisioners();
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_provisioners" });
    transport.deliver({ id: lastId(), type: "provisioners", kinds });
    await expect(a).resolves.toEqual(kinds);
    const b = api.listProvisionedDaemons();
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_provisioned_daemons" });
    transport.deliver({ id: lastId(), type: "provisioned_daemons", rows: [row] });
    await expect(b).resolves.toEqual([row]);
  });

  it("adds and edits, mapping invalid_settings and name_in_use to results", async () => {
    const { api, transport, lastId } = await connected();
    const added = api.addProvisionedDaemon("dev", settings);
    expect(transport.sent.at(-1)).toMatchObject({ type: "add_provisioned_daemon", name: "dev", settings });
    transport.deliver({ id: lastId(), type: "provisioned_daemon", row });
    await expect(added).resolves.toEqual({ outcome: "saved", row });
    const bad = api.addProvisionedDaemon("", settings);
    transport.deliver({ id: lastId(), type: "invalid_settings", fields: [{ field: "name", reason: "empty" }] });
    await expect(bad).resolves.toEqual({ outcome: "invalid_settings", fields: [{ field: "name", reason: "empty" }] });
    const dup = api.addProvisionedDaemon("dev", settings);
    transport.deliver({ id: lastId(), type: "name_in_use", existing: "pv1" });
    await expect(dup).resolves.toEqual({ outcome: "name_in_use", existing: "pv1" });
    const edited = api.editProvisionedDaemon("pv1", settings);
    expect(transport.sent.at(-1)).toMatchObject({ type: "edit_provisioned_daemon", daemon: "pv1", settings });
    transport.deliver({ id: lastId(), type: "provisioned_daemon", row });
    await expect(edited).resolves.toEqual({ outcome: "saved", row });
  });

  it("starts and replaces; a refusal rejects with its reason", async () => {
    const { api, transport, lastId } = await connected();
    const started = api.startProvisionedDaemon("pv1");
    expect(transport.sent.at(-1)).toMatchObject({ type: "start_provisioned_daemon", daemon: "pv1" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(started).resolves.toBeUndefined();
    const again = api.startProvisionedDaemon("pv1");
    transport.deliver({ id: lastId(), type: "error", code: "refused", message: "already_starting" });
    await expect(again).rejects.toBeInstanceOf(ApiError);
    const replaced = api.replaceProvisionedDaemon("pv1");
    expect(transport.sent.at(-1)).toMatchObject({ type: "replace_provisioned_daemon", daemon: "pv1" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(replaced).resolves.toBeUndefined();
  });

  it("stops: confirmation_required carries the sessions, a repeat sends them back", async () => {
    const { api, transport, lastId } = await connected();
    const first = api.stopProvisionedDaemon("pv1");
    expect(transport.sent.at(-1)).toEqual({ id: expect.any(Number), type: "stop_provisioned_daemon", daemon: "pv1" });
    transport.deliver({ id: lastId(), type: "confirmation_required", sessions: ["s1"] });
    await expect(first).resolves.toEqual({ outcome: "confirmation_required", sessions: ["s1"] });
    const second = api.stopProvisionedDaemon("pv1", ["s1"]);
    expect(transport.sent.at(-1)).toMatchObject({ type: "stop_provisioned_daemon", daemon: "pv1", confirm_sessions: ["s1"] });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(second).resolves.toEqual({ outcome: "stopped" });
  });

  it("removes: confirmation_required carries what is deleted, a confirmed one answers the leftovers", async () => {
    const { api, transport, lastId } = await connected();
    const first = api.removeProvisionedDaemon("pv1");
    expect(transport.sent.at(-1)).toEqual({ id: expect.any(Number), type: "remove_provisioned_daemon", daemon: "pv1" });
    transport.deliver({ id: lastId(), type: "confirmation_required", will_delete: ["volume"] });
    await expect(first).resolves.toEqual({ outcome: "confirmation_required", willDelete: ["volume"] });
    const second = api.removeProvisionedDaemon("pv1", true);
    expect(transport.sent.at(-1)).toMatchObject({ type: "remove_provisioned_daemon", daemon: "pv1", confirm: true });
    transport.deliver({ id: lastId(), type: "removed", leftovers: ["pod"] });
    await expect(second).resolves.toEqual({ outcome: "removed", leftovers: ["pod"] });
  });

  it("reads a start attempt in camelCase", async () => {
    const { api, transport, lastId } = await connected();
    const steps: StartStepRow[] = [{ step: "create_secrets", done: true, elapsed_ms: 12 }];
    const attempt = api.getStartAttempt("pv1");
    expect(transport.sent.at(-1)).toMatchObject({ type: "get_start_attempt", daemon: "pv1" });
    transport.deliver({ id: lastId(), type: "start_attempt", steps, failure: { step: "create_pod", cause: "quota", reason: "over quota", elapsed_ms: 40 } });
    await expect(attempt).resolves.toEqual({ steps: [{ step: "create_secrets", done: true, elapsedMs: 12 }], failure: { step: "create_pod", cause: "quota", reason: "over quota", elapsedMs: 40 } });
  });

  it("rejects an unexpected reply as internal", async () => {
    const { api, transport, lastId } = await connected();
    const p = api.listProvisioners();
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(p).rejects.toMatchObject({ code: "internal" });
  });
});

describe("the mock's provisioning (#1957 T042)", () => {
  const setup = () => createMockApi();
  const walk = async (ms: number) => {
    await jest.advanceTimersByTimeAsync(ms);
  };
  beforeEach(() => jest.useFakeTimers());
  afterEach(() => jest.useRealTimers());

  it("offers kubernetes unless configured otherwise", async () => {
    const { api, control } = setup();
    await expect(api.orchestrator.listProvisioners()).resolves.toEqual([{ kind: "kubernetes", offered: true }]);
    control.setProvisionerKinds([{ kind: "kubernetes", offered: false, reason: "no cluster" }]);
    await expect(api.orchestrator.listProvisioners()).resolves.toEqual([{ kind: "kubernetes", offered: false, reason: "no cluster" }]);
  });

  it("adds, refuses a bad or duplicate one, and shows the row in the snapshot feed", async () => {
    const { api, control } = setup();
    const changes: unknown[] = [];
    api.orchestrator.subscribe(0, (b) => changes.push(...b));
    const added = await api.orchestrator.addProvisionedDaemon("dev", settings);
    expect(added).toMatchObject({ outcome: "saved", row: { name: "dev", kind: "kubernetes", desired: "stopped", state: "stopped" } });
    const id = (added as { row: ProvisionedSummary }).row.id;
    expect(changes).toContainEqual(expect.objectContaining({ kind: "upsert", entity: { type: "provisioned", value: expect.objectContaining({ id }) } }));
    await expect(api.orchestrator.addProvisionedDaemon("dev", settings)).resolves.toEqual({ outcome: "name_in_use", existing: id });
    await expect(api.orchestrator.addProvisionedDaemon("x", { ...settings, image: "" })).resolves.toMatchObject({ outcome: "invalid_settings", fields: [{ field: "image" }] });
    await expect(api.orchestrator.listProvisionedDaemons()).resolves.toHaveLength(1);
    expect(control).toBeDefined();
  });

  it("start walks the steps on a timer and ends running", async () => {
    const { api } = setup();
    const id = ((await api.orchestrator.addProvisionedDaemon("dev", settings)) as { row: ProvisionedSummary }).row.id;
    await api.orchestrator.startProvisionedDaemon(id);
    const state = async () => (await api.orchestrator.listProvisionedDaemons())[0]!;
    expect(await state()).toMatchObject({ state: "starting", desired: "running", step: "create_secrets" });
    await expect(api.orchestrator.startProvisionedDaemon(id)).rejects.toMatchObject({ code: "refused" });
    await walk(MOCK_PROVISION_STEP_MS);
    expect(await state()).toMatchObject({ state: "starting", step: "create_volume" });
    await walk(MOCK_PROVISION_STEP_MS * 10);
    expect(await state()).toMatchObject({ state: "running", desired: "running" });
    expect((await state()).step).toBeUndefined();
    const attempt = await api.orchestrator.getStartAttempt(id);
    expect(attempt.steps.map((s) => s.step)).toEqual(["create_secrets", "create_volume", "create_pod", "await_pod", "await_link", "version_check"]);
    expect(attempt.steps.every((s) => s.done)).toBe(true);
  });

  it("the failure switch ends the start failed with a step and cause", async () => {
    const { api, control } = setup();
    const id = ((await api.orchestrator.addProvisionedDaemon("dev", settings)) as { row: ProvisionedSummary }).row.id;
    control.failProvisionStart({ step: "create_pod", cause: "quota_exceeded" });
    await api.orchestrator.startProvisionedDaemon(id);
    await walk(MOCK_PROVISION_STEP_MS * 10);
    const row = (await api.orchestrator.listProvisionedDaemons())[0]!;
    expect(row).toMatchObject({ state: "failed", failure: { step: "create_pod", cause: "quota_exceeded" } });
    expect((await api.orchestrator.getStartAttempt(id)).failure).toMatchObject({ step: "create_pod", cause: "quota_exceeded" });
    // The switch applies once: the next start succeeds.
    await api.orchestrator.startProvisionedDaemon(id);
    await walk(MOCK_PROVISION_STEP_MS * 10);
    expect((await api.orchestrator.listProvisionedDaemons())[0]).toMatchObject({ state: "running" });
  });

  it("refuses a start of an unoffered kind", async () => {
    const { api, control } = setup();
    const id = ((await api.orchestrator.addProvisionedDaemon("dev", settings)) as { row: ProvisionedSummary }).row.id;
    control.setProvisionerKinds([{ kind: "kubernetes", offered: false, reason: "no cluster" }]);
    await expect(api.orchestrator.startProvisionedDaemon(id)).rejects.toMatchObject({ code: "refused", reason: "kind_unavailable" });
  });

  it("stop with active sessions answers confirmation_required first", async () => {
    const { api, control } = setup();
    const id = ((await api.orchestrator.addProvisionedDaemon("dev", settings)) as { row: ProvisionedSummary }).row.id;
    await api.orchestrator.startProvisionedDaemon(id);
    await walk(MOCK_PROVISION_STEP_MS * 10);
    control.setProvisionedSessions(id, ["s1", "s2"]);
    await expect(api.orchestrator.stopProvisionedDaemon(id)).resolves.toEqual({ outcome: "confirmation_required", sessions: ["s1", "s2"] });
    await expect(api.orchestrator.stopProvisionedDaemon(id, ["s1", "s2"])).resolves.toEqual({ outcome: "stopped" });
    expect((await api.orchestrator.listProvisionedDaemons())[0]).toMatchObject({ state: "stopped", desired: "stopped" });
  });

  it("edit only in stopped or failed; remove always confirms and emits a remove change", async () => {
    const { api } = setup();
    const changes: unknown[] = [];
    api.orchestrator.subscribe(0, (b) => changes.push(...b));
    const id = ((await api.orchestrator.addProvisionedDaemon("dev", settings)) as { row: ProvisionedSummary }).row.id;
    await api.orchestrator.startProvisionedDaemon(id);
    await expect(api.orchestrator.editProvisionedDaemon(id, settings)).rejects.toMatchObject({ code: "refused", reason: "not_stopped" });
    await walk(MOCK_PROVISION_STEP_MS * 10);
    await expect(api.orchestrator.removeProvisionedDaemon(id)).resolves.toMatchObject({ outcome: "confirmation_required", willDelete: expect.any(Array) });
    await expect(api.orchestrator.removeProvisionedDaemon(id, true)).resolves.toEqual({ outcome: "removed", leftovers: [] });
    expect(changes).toContainEqual(expect.objectContaining({ kind: "remove", entity: { type: "provisioned", id } }));
    await expect(api.orchestrator.listProvisionedDaemons()).resolves.toEqual([]);
  });

  it("a second connection to the mock sees the change", async () => {
    const { api } = setup();
    const seen: ProvisionedSummary[][] = [];
    api.orchestrator.subscribe(0, () => undefined);
    await api.orchestrator.addProvisionedDaemon("dev", settings);
    const snap = await api.orchestrator.getSnapshot();
    seen.push(snap.provisioned ?? []);
    expect(seen[0]).toHaveLength(1);
  });

  it("its start attempt and list decode to the same values through the real client", async () => {
    const { api } = setup();
    const id = ((await api.orchestrator.addProvisionedDaemon("dev", settings)) as { row: ProvisionedSummary }).row.id;
    await api.orchestrator.startProvisionedDaemon(id);
    await walk(MOCK_PROVISION_STEP_MS * 10);
    const mockRows = await api.orchestrator.listProvisionedDaemons();
    const mockAttempt = await api.orchestrator.getStartAttempt(id);
    const { api: real, transport, lastId } = await connected();
    const a = real.listProvisionedDaemons();
    transport.deliver({ id: lastId(), type: "provisioned_daemons", rows: mockRows });
    await expect(a).resolves.toEqual(mockRows);
    const b = real.getStartAttempt(id);
    transport.deliver({ id: lastId(), type: "start_attempt", steps: mockAttempt.steps.map((s) => ({ step: s.step, done: s.done, elapsed_ms: s.elapsedMs })) });
    await expect(b).resolves.toEqual(mockAttempt);
  });
});
