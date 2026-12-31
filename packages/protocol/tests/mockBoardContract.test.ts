// The board contract against the client's fake backend (#2814 FR-062, research R12): seeded with the
// rows of a scenario, the mock answers every request as `vectors/board-scenarios.json` says and its
// changes lead to the same rows in the same order, and the real client decodes the orchestrator's frames of that file to
// what the mock gives the app. `ws_board_contract.rs` checks the same file against the orchestrator.
import { ApiError, applyChanges, changeFromWire, type Api, type Change, type RegistryPatch } from "../src";
import type { AutoFix, Change as WireChange, DecidedHead, PrRow, TaskDecision, TaskRow } from "../src/generated/client-api";
import { createMockApi } from "../src/mock";
import { RealOrchestratorApi } from "../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "./fakes";
import scenarios from "./vectors/board-scenarios.json";

/** The time of every change the mock makes itself, Unix seconds. */
const NOW = 1_700_000_100;
beforeEach(() => void jest.spyOn(Date, "now").mockReturnValue(NOW * 1000));
afterEach(() => void jest.restoreAllMocks());

type Json = Record<string, unknown>;
interface Step {
  role: "owner" | "operator" | "viewer";
  send: Json;
  answer: Json;
  changes: Json[];
}
interface Push {
  push: Json[];
}
interface Scenario {
  name: string;
  seed: { tasks: Json[]; plans?: { task: string; body: string; recorded_at: number }[]; prs?: { task: string; repository: string; number: number; head: string }[] };
  steps: (Step | Push)[];
}

/** A patch as the app writes it. */
const patchOf = ({ require_approval, ...patch }: Json): RegistryPatch => ({ ...patch, ...(require_approval === undefined ? {} : { requireApproval: require_approval as boolean }) });

/** The API call that sends `send`: how the app reaches this request. */
function call(api: Api["orchestrator"], send: Json): Promise<unknown> {
  switch (send.type) {
    case "reorder_queue_task":
      return api.reorderQueueTask(send.task as string, send.position as number);
    case "cancel_queue_task":
      return api.cancelQueueTask(send.task as string);
    case "hold_task":
      return api.holdTask(send.task as string);
    case "set_task_auto_fix":
      return api.setTaskAutoFix(send.task as string, send.value as AutoFix);
    case "resume_task":
      return api.resumeTask(send.task as string);
    case "get_first_room":
      return api.getFirstRoom(send.task as string);
    case "run_task_first":
      return api.runTaskFirst(send.task as string, send.hold as string[]);
    case "clear_task_first":
      return api.clearTaskFirst(send.task as string);
    case "remove_task_dependency":
      return api.removeTaskDependency(send.task as string);
    case "decide_task":
      return api.decideTask(send.task as string, send.decision as TaskDecision, send.heads as DecidedHead[], send.note as string | undefined);
    case "withdraw_approval":
      return api.withdrawApproval(send.task as string);
    case "retry_merge":
      return api.retryMerge(send.task as string);
    case "get_task_plan":
      return api.getTaskPlan(send.task as string);
    case "update_project":
      return api.updateProject(send.project as string, patchOf(send.patch as Json));
    default:
      throw new Error(`no call for ${String(send.type)}: add it here with the scenario`);
  }
}

/** What the app gets of an answer: the row or the refusal, without the frame around it. */
const outcome = async (pending: Promise<unknown>): Promise<unknown> => {
  try {
    return { value: await pending };
  } catch (error) {
    if (!(error instanceof ApiError)) throw error;
    return { code: error.code, ...(error.reason === undefined ? {} : { reason: error.reason }) };
  }
};

/** `value` with the bound `"$name"` placeholders filled; an error's `"$message"` is free text. */
function fill<T>(value: T, bound: Record<string, unknown>): T {
  if (typeof value === "string" && value.startsWith("$")) {
    if (value === "$message") return "for people" as T;
    if (!(value in bound)) throw new Error(`${value} is not bound`);
    return bound[value] as T;
  }
  if (Array.isArray(value)) return value.map((v) => fill(v, bound)) as T;
  if (value !== null && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, fill(v, bound)])) as T;
  return value;
}

/** The board's rows in order after `changes`: what the app shows. The orchestrator's feed also says where each row goes. */
/** The mock fills a task's `settings` (#3247); the orchestrator of the shared vectors sends none yet. */
const unsettled = <T,>(value: T): T => JSON.parse(JSON.stringify(value ?? null, (key, at: unknown) => (key === "settings" ? undefined : at))) as T;
const rowsAfter = (rows: TaskRow[], changes: Change[]): TaskRow[] => unsettled(applyChanges({ seq: 0, daemons: [], projects: [], locations: [], sessions: [], tasks: rows }, changes).tasks ?? []);

const decoded = (changes: Json[]) => changes.map((c, at) => changeFromWire({ seq: at + 1, ...c } as unknown as WireChange));

async function seededMock(scenario: Scenario) {
  const { api, control } = createMockApi();
  const project = (await api.orchestrator.listProjectRegistry())[0]!.identity;
  const coordinator = (await api.orchestrator.createCoordinator("api", [project])).id;
  const bound = { $project: project, $coordinator: coordinator, $cancelled_at: NOW, $decided_at: NOW, $decided_by: "you", $held_at: NOW, $held_again_at: NOW, $resumed_at: NOW, $first_at: NOW, $first_again_at: NOW };
  const rows = fill(scenario.seed.tasks, bound) as unknown as TaskRow[];
  control.pushBatch(rows.map((value) => ({ kind: "upsert", entity: { type: "task", value } })));
  for (const { task, body, recorded_at } of scenario.seed.plans ?? []) control.setTaskPlan(task, { body, recordedAt: recorded_at });
  // Each waits for a review on GitHub, as `ws_board_contract.rs` seeds it.
  const prs = (scenario.seed.prs ?? []).map(({ task, repository, number, head }): PrRow => ({ key: `${project}/${repository}#${number}`, coordinator, project, repository, number, state: "open", ci: "passing", failing_checks: [], review: "none", head: head.slice(0, 7), head_full: head, units: [`u-${task}`], ended: false }));
  control.pushBatch(prs.map((value) => ({ kind: "upsert", entity: { type: "pr", value } })));
  control.setReviewRequired(prs.map((p) => p.key));
  const seen: Change[] = [];
  api.orchestrator.subscribe(0, (changes) => seen.push(...changes));
  seen.length = 0;
  return { api, control, bound, seen, rows };
}

async function connectedClient() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  return { transport, api };
}

describe("the fake backend keeps the board contract (#2814 FR-062)", () => {
  it.each((scenarios as unknown as Scenario[]).map((s) => [s.name, s] as const))("%s", async (_name, scenario) => {
    const { api, control, bound, seen, rows: seeded } = await seededMock(scenario);
    let rows = seeded;
    const real = await connectedClient();
    for (const step of scenario.steps) {
      if ("push" in step) {
        const pushed = decoded(fill(step.push, bound));
        control.pushBatch(pushed.map(({ seq: _seq, ...change }) => change));
        rows = rowsAfter(rows, pushed);
        seen.length = 0;
        continue;
      }
      const send = fill(step.send, bound);
      const answer = fill(step.answer, bound);
      // The real client sends this very request and decodes the orchestrator's answer to it.
      const pending = outcome(call(real.api as unknown as Api["orchestrator"], send));
      const { id, ...asked } = real.transport.sent.at(-1)!;
      expect(asked).toEqual(send);
      real.transport.deliver({ id, ...answer });
      const expected = await pending;
      // The mock gives the app the same.
      control.setOwner(step.role === "owner");
      control.setRole(step.role);
      expect(unsettled(await outcome(call(api.orchestrator, send)))).toEqual(unsettled(expected));
      const next = rowsAfter(rows, decoded(fill(step.changes, bound)));
      expect(rowsAfter(rows, seen.splice(0))).toEqual(next);
      rows = next;
    }
  });
});

describe("an item whose pull request was closed on GitHub (#2814 FR-041)", () => {
  it.each([
    ["request_changes", "implement"],
    ["reject_close", "rejected"],
    ["reject_todo", "todo"],
  ] as const)("%s needs no pull request, an approval does", async (decision, phase) => {
    const scenario = (scenarios as unknown as Scenario[]).find((s) => s.seed.prs?.some((p) => p.task === "t1"))!;
    const { api, control } = await seededMock(scenario);
    const prs = (await api.orchestrator.getSnapshot()).prs ?? [];
    control.pushBatch(prs.map((pr) => ({ kind: "upsert", entity: { type: "pr", value: { ...pr, state: "closed" } } })));
    const seen = [{ repository: "a", number: 11, head: "h1" }];
    await expect(api.orchestrator.decideTask("t1", "approve", [])).rejects.toMatchObject({ reason: "heads_changed" });
    await expect(api.orchestrator.decideTask("t1", decision, seen, "no")).rejects.toMatchObject({ reason: "heads_changed" });
    expect((await api.orchestrator.decideTask("t1", decision, [], "no")).phase).toBe(phase);
  });
});
