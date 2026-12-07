// #2061 T268: the spawn tree. Agent tool calls are the runs, nested by the run their call came from;
// a run's entries leave the main flow and show under its call, folded until opened.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import {
  daemonId,
  projectId,
  sessionId,
  type ContentEntry,
  type TranscriptEvent,
} from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../src/features/transcript/TranscriptView";
import { spawnTree } from "../../src/features/transcript/spawnTree";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";
import {
  call,
  exited,
  failedResult,
  outcome,
  result,
  said,
  status,
} from "../support/entries";

const ref = {
  daemon: daemonId("d1"),
  project: projectId("p1"),
  session: sessionId("s9"),
};

// The main agent starts Explore; Explore reads a file and starts a nested general-purpose run, which
// is still going; Explore itself has answered.
const ENTRIES: ContentEntry[] = [
  said(1, "Let me look."),
  call(
    2,
    "t1",
    'Task {"subagent_type":"Explore","description":"Find the tests","prompt":"…"}',
  ),
  said(3, "Looking.", "t1"),
  call(4, "r1", 'Read {"file_path":"a.ts"}', "t1"),
  result(5, "r1", "file body", "t1"),
  call(6, "t2", 'Agent {"description":"Check CI"}', "t1"),
  said(7, "Checking.", "t2"),
  result(8, "t1", "Found them."),
  said(9, "Done."),
];

describe("spawnTree", () => {
  it("nests agent tool calls by their run, with type, description and state", () => {
    const tree = spawnTree(ENTRIES);
    expect(tree.roots).toEqual([
      {
        id: "t1",
        agentType: "Explore",
        description: "Find the tests",
        running: false,
        end: null,
        children: [
          {
            id: "t2",
            agentType: null,
            description: "Check CI",
            running: true,
            end: null,
            children: [],
          },
        ],
      },
    ]);
    expect(tree.main.map((e) => e.seq)).toEqual([1, 2, 8, 9]);
    expect(tree.entriesOf("t1").map((e) => e.seq)).toEqual([3, 4, 5, 6]);
    expect(tree.entriesOf("t2").map((e) => e.seq)).toEqual([7]);
  });

  it("keeps an entry in the main flow when its run's call is not held", () => {
    const tree = spawnTree([
      said(1, "orphan", "gone"),
      call(2, "b", 'Bash {"command":"ls"}'),
    ]);
    expect(tree.roots).toEqual([]);
    expect(tree.main.map((e) => e.seq)).toEqual([1, 2]);
  });

  it("ends a run whose result never came once a turn outcome follows its call, or the session ended", () => {
    expect(
      spawnTree([call(1, "t", "Task {}"), outcome(2)]).roots[0]!.running,
    ).toBe(false);
    expect(
      spawnTree([outcome(1), call(2, "t", "Task {}")]).roots[0]!.running,
    ).toBe(true);
    // An unreadable line is a status entry too, but no turn outcome, even with usage.
    expect(
      spawnTree([call(1, "t", "Task {}"), status(2, { output_tokens: 1 })])
        .roots[0]!.running,
    ).toBe(true);
    expect(spawnTree([call(1, "t", "Task {}")], true).roots[0]!.running).toBe(
      false,
    );
  });

  // 2198 M4 (FR-010).
  it("ends every run, a background one included, when the CLI exits mid-turn", () => {
    const BG = 'Task {"description":"Watch","run_in_background":true}';
    const tree = spawnTree([
      call(1, "t", "Task {}"),
      call(2, "b", BG),
      result(3, "b", "launched"),
      said(4, "Working.", "t"),
      exited(5),
    ]);
    expect(tree.roots.map((r) => r.running)).toEqual([false, false]);
    // A run started after the exit, in the restarted CLI, is not ended by it.
    expect(
      spawnTree([exited(1), call(2, "t", "Task {}")]).roots[0]!.running,
    ).toBe(true);
  });

  it("keeps a background run going past its launch answer and its turn's end, until it reports finished", () => {
    const BG = 'Task {"description":"Watch","run_in_background":true}';
    const launched = [
      call(1, "b", BG),
      result(2, "b", "Async agent launched."),
      outcome(3),
    ];
    expect(spawnTree(launched).roots[0]!.running).toBe(true);
    expect(
      spawnTree([...launched, said(4, "Built.", "b"), result(5, "b", "Built.")])
        .roots[0]!.running,
    ).toBe(false);
    expect(spawnTree(launched, true).roots[0]!.running).toBe(false);
    // A background call the turn ended before it launched (denied, interrupted) never ran.
    expect(spawnTree([call(1, "b", BG), outcome(2)]).roots[0]!.running).toBe(
      false,
    );
    // A run started inside a background run outlives the main turn too, until its own result.
    const nested = [
      call(1, "b", BG),
      result(2, "b", "launched"),
      call(3, "c", "Task {}", "b"),
      outcome(4),
    ];
    expect(spawnTree(nested).roots[0]!.children[0]!.running).toBe(true);
    expect(
      spawnTree([...nested, result(5, "c", "done", "b")]).roots[0]!.children[0]!
        .running,
    ).toBe(false);
    // `run_in_background: false` is an ordinary run.
    expect(
      spawnTree([
        call(1, "f", 'Task {"run_in_background":false}'),
        result(2, "f", "done"),
      ]).roots[0]!.running,
    ).toBe(false);
  });

  // #2232 US1 (FR-001, FR-002, SC-001).
  it("ends a background run as error on an error result and as exited on an idle CLI exit; a successful one runs on", () => {
    const BG = 'Task {"description":"Watch","run_in_background":true}';
    const refused = spawnTree([
      call(1, "b", BG),
      failedResult(2, "b", "refused"),
    ]).roots[0]!;
    expect([refused.running, refused.end]).toEqual([false, "error"]);
    const launched = [call(1, "b", BG), result(2, "b", "launched"), outcome(3)];
    const live = spawnTree(launched).roots[0]!;
    expect([live.running, live.end]).toEqual([true, null]);
    const gone = spawnTree([...launched, exited(4)]).roots[0]!;
    expect([gone.running, gone.end]).toEqual([false, "exited"]);
    const done = spawnTree([...launched, result(4, "b", "Built."), exited(5)])
      .roots[0]!;
    expect([done.running, done.end]).toEqual([false, null]);
    // Another session's tree is its own entries: an exit in one ends nothing in the other.
    expect(spawnTree(launched).roots[0]!.running).toBe(true);
  });

  it("does not mark a foreground run exited when a turn end closed it before the CLI exit", () => {
    const run = spawnTree([call(1, "t", "Task {}"), outcome(2), exited(3)])
      .roots[0]!;
    expect([run.running, run.end]).toEqual([false, null]);
  });

  it("places an entry under a run only when the run's call came first, so there are no cycles", () => {
    const tree = spawnTree([
      call(1, "t", "Task {}", "t"),
      call(2, "u", "Task {}", "v"),
      call(3, "v", "Task {}", "u"),
    ]);
    expect(tree.roots.map((r) => [r.id, r.children.map((c) => c.id)])).toEqual([
      ["t", []],
      ["u", ["v"]],
    ]);
    expect(tree.main.map((e) => e.seq)).toEqual([1, 2]);
  });

  it("starts a run at the first call of its id only", () => {
    const tree = spawnTree([
      call(1, "t", "Task {}"),
      call(2, "t", "Task {}"),
      said(3, "in", "t"),
    ]);
    expect(tree.roots).toHaveLength(1);
    expect(tree.main.filter((e) => tree.isRun(e)).map((e) => e.seq)).toEqual([
      1,
    ]);
  });

  it("reads no type or description from a call whose input was cut", () => {
    const tree = spawnTree([call(1, "t", 'Task {"subagent_type":"Expl')]);
    expect(tree.roots).toEqual([
      {
        id: "t",
        agentType: null,
        description: null,
        running: true,
        end: null,
        children: [],
      },
    ]);
  });
});

function scripted() {
  const mock = createMockApi();
  const listeners = new Set<(e: TranscriptEvent) => void>();
  mock.api.orchestrator.openTranscript = () => ({
    close: () => undefined,
    onEvent: (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  });
  const send = (e: TranscriptEvent) =>
    act(async () => [...listeners].forEach((cb) => cb(e)));
  return { mock, send };
}

describe("spawn tree in the transcript", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists the runs as a tree in the header, in English and Polish, instead of the hook rows", async () => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(
      <TranscriptView
        daemon={ref.daemon}
        project={ref.project}
        sessionId={ref.session}
        agents={[{ id: "a1", agentType: "Explore", running: true }]}
      />,
      mock,
    );
    await view;
    await send({ type: "opened", entries: ENTRIES });
    const rows = screen.getAllByTestId("spawn-run");
    expect(rows.map((r) => r.props.accessibilityLabel)).toEqual([
      "Explore, finished: Find the tests",
      "Agent, running: Check CI",
    ]);
    expect(
      rows.map((r) => StyleSheet.flatten(r.props.style).marginStart),
    ).toEqual([0, 16]);
    expect(screen.queryAllByTestId("agent-row")).toHaveLength(0);
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(
      screen.getAllByTestId("spawn-run").map((r) => r.props.accessibilityLabel),
    ).toEqual([
      "Explore, zakończony: Find the tests",
      "Agent, w toku: Check CI",
    ]);
  });

  it("names a failed and an exited background run in English and Polish", async () => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(
      <TranscriptView
        daemon={ref.daemon}
        project={ref.project}
        sessionId={ref.session}
      />,
      mock,
    );
    await view;
    const BG = (d: string) =>
      `Task {"subagent_type":"Explore","description":"${d}","run_in_background":true}`;
    await send({
      type: "opened",
      entries: [
        call(1, "a", BG("Refused")),
        failedResult(2, "a", "denied"),
        call(3, "b", BG("Watch")),
        result(4, "b", "launched"),
        outcome(5),
        exited(6),
      ],
    });
    const labels = () =>
      screen.getAllByTestId("spawn-run").map((r) => r.props.accessibilityLabel);
    expect(labels()).toEqual([
      "Explore, failed: Refused",
      "Explore, ended: the CLI exited: Watch",
    ]);
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(labels()).toEqual([
      "Explore, błąd: Refused",
      "Explore, przerwany: CLI zakończyło działanie: Watch",
    ]);
  });

  it("folds a run's entries under its call until opened, nested runs too", async () => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(
      <TranscriptView
        daemon={ref.daemon}
        project={ref.project}
        sessionId={ref.session}
      />,
      mock,
    );
    await view;
    await send({ type: "opened", entries: ENTRIES });
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(4);
    expect(screen.queryByText("Looking.")).toBeNull();
    await act(async () =>
      fireEvent.press(
        screen.getByRole("button", { name: "Show the run (4 entries)" }),
      ),
    );
    expect(screen.getByText("Looking.")).toBeTruthy();
    expect(screen.queryByText("Checking.")).toBeNull();
    await act(async () =>
      fireEvent.press(
        screen.getByRole("button", { name: "Show the run (1 entry)" }),
      ),
    );
    expect(screen.getByText("Checking.")).toBeTruthy();
    await act(async () =>
      fireEvent.press(
        screen.getAllByRole("button", { name: "Hide the run" })[0]!,
      ),
    );
    expect(screen.queryByText("Looking.")).toBeNull();
  });

  it("shows a run's prompts under its fold, open or folded, once, with their outcome", async () => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(
      <TranscriptView
        daemon={ref.daemon}
        project={ref.project}
        sessionId={ref.session}
      />,
      mock,
    );
    await view;
    const prompt = {
      id: 1,
      tool_use_id: "b1",
      tool_name: "Bash",
      input_preview: "{}",
      ask: { kind: "tool" as const },
    };
    // A nested run's prompt counts too; the repeated call block draws no second card.
    const entries = [
      call(1, "t1", 'Task {"subagent_type":"Explore"}'),
      call(2, "t2", "Task {}", "t1"),
      call(3, "b1", 'Bash {"command":"ls"}', "t2"),
      call(4, "b1", 'Bash {"command":"ls"}', "t2"),
    ];
    await send({ type: "opened", entries, prompts: [prompt] });
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(1);
    const card = screen.getByTestId("permission-card");
    // Opening the runs keeps the same card (its state is not lost) and draws no other.
    await act(async () =>
      fireEvent.press(
        screen.getByRole("button", { name: "Show the run (1 entry)" }),
      ),
    );
    await act(async () =>
      fireEvent.press(
        screen.getByRole("button", { name: "Show the run (2 entries)" }),
      ),
    );
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(4);
    expect(screen.getByTestId("permission-card")).toBe(card);
    await act(async () =>
      fireEvent.press(
        screen.getAllByRole("button", { name: "Hide the run" })[0]!,
      ),
    );
    expect(screen.getByTestId("permission-card")).toBe(card);
    await send({
      type: "permission_resolved",
      prompt: 1,
      resolution: "allowed",
    });
    expect(screen.getByTestId("permission-resolution")).toHaveTextContent(
      "Allowed.",
    );
  });
});
