// #2061 T268: the spawn tree. Agent tool calls are the runs, nested by the run their call came from;
// a run's entries leave the main flow and show under its call, folded until opened.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId, projectId, sessionId, type ContentEntry, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../src/features/transcript/TranscriptView";
import { spawnTree } from "../../src/features/transcript/spawnTree";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";
import { call, result, said, status } from "../support/entries";

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

// The main agent starts Explore; Explore reads a file and starts a nested general-purpose run, which
// is still going; Explore itself has answered.
const ENTRIES: ContentEntry[] = [
  said(1, "Let me look."),
  call(2, "t1", 'Task {"subagent_type":"Explore","description":"Find the tests","prompt":"…"}'),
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
        children: [{ id: "t2", agentType: null, description: "Check CI", running: true, children: [] }],
      },
    ]);
    expect(tree.main.map((e) => e.seq)).toEqual([1, 2, 8, 9]);
    expect(tree.entriesOf("t1").map((e) => e.seq)).toEqual([3, 4, 5, 6]);
    expect(tree.entriesOf("t2").map((e) => e.seq)).toEqual([7]);
  });

  it("keeps an entry in the main flow when its run's call is not held", () => {
    const tree = spawnTree([said(1, "orphan", "gone"), call(2, "b", 'Bash {"command":"ls"}')]);
    expect(tree.roots).toEqual([]);
    expect(tree.main.map((e) => e.seq)).toEqual([1, 2]);
  });

  it("ends a run whose result never came once a turn outcome follows its call, or the session ended", () => {
    const outcome = (seq: number) => status(seq, { output_tokens: 1 });
    expect(spawnTree([call(1, "t", "Task {}"), outcome(2)]).roots[0]!.running).toBe(false);
    expect(spawnTree([outcome(1), call(2, "t", "Task {}")]).roots[0]!.running).toBe(true);
    // An unreadable line is a status entry without usage: no turn ended.
    expect(spawnTree([call(1, "t", "Task {}"), status(2)]).roots[0]!.running).toBe(true);
    expect(spawnTree([call(1, "t", "Task {}")], true).roots[0]!.running).toBe(false);
  });

  it("places an entry under a run only when the run's call came first, so there are no cycles", () => {
    const tree = spawnTree([call(1, "t", "Task {}", "t"), call(2, "u", "Task {}", "v"), call(3, "v", "Task {}", "u")]);
    expect(tree.roots.map((r) => [r.id, r.children.map((c) => c.id)])).toEqual([["t", []], ["u", ["v"]]]);
    expect(tree.main.map((e) => e.seq)).toEqual([1, 2]);
  });

  it("starts a run at the first call of its id only", () => {
    const tree = spawnTree([call(1, "t", "Task {}"), call(2, "t", "Task {}"), said(3, "in", "t")]);
    expect(tree.roots).toHaveLength(1);
    expect(tree.main.filter((e) => tree.isRun(e)).map((e) => e.seq)).toEqual([1]);
  });

  it("reads no type or description from a call whose input was cut", () => {
    const tree = spawnTree([call(1, "t", 'Task {"subagent_type":"Expl')]);
    expect(tree.roots).toEqual([{ id: "t", agentType: null, description: null, running: true, children: [] }]);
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
  const send = (e: TranscriptEvent) => act(async () => [...listeners].forEach((cb) => cb(e)));
  return { mock, send };
}

describe("spawn tree in the transcript", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists the runs as a tree in the header, in English and Polish, before the hook rows", async () => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} agents={[{ id: "a1", agentType: "Explore", running: true }]} />, mock);
    await view;
    await send({ type: "opened", entries: ENTRIES });
    const rows = screen.getAllByTestId("spawn-run");
    expect(rows.map((r) => r.props.accessibilityLabel)).toEqual(["Explore, finished: Find the tests", "Agent, running: Check CI"]);
    expect(rows.map((r) => StyleSheet.flatten(r.props.style).marginStart)).toEqual([0, 16]);
    expect(screen.queryAllByTestId("agent-row")).toHaveLength(0);
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(screen.getAllByTestId("spawn-run").map((r) => r.props.accessibilityLabel)).toEqual(["Explore, zakończony: Find the tests", "Agent, w toku: Check CI"]);
  });

  it("folds a run's entries under its call until opened, nested runs too", async () => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} />, mock);
    await view;
    await send({ type: "opened", entries: ENTRIES });
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(4);
    expect(screen.queryByText("Looking.")).toBeNull();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Show the run (4 entries)" })));
    expect(screen.getByText("Looking.")).toBeTruthy();
    expect(screen.queryByText("Checking.")).toBeNull();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Show the run (1 entry)" })));
    expect(screen.getByText("Checking.")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getAllByRole("button", { name: "Hide the run" })[0]!));
    expect(screen.queryByText("Looking.")).toBeNull();
  });

  it("shows a prompt waiting inside a folded run under its fold, once, until answered", async () => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} />, mock);
    await view;
    const prompt = { id: 1, tool_use_id: "b1", tool_name: "Bash", input_preview: "{}", ask: { kind: "tool" as const } };
    // A nested run's prompt counts too; the repeated call block draws no second card.
    const entries = [call(1, "t1", 'Task {"subagent_type":"Explore"}'), call(2, "t2", "Task {}", "t1"), call(3, "b1", 'Bash {"command":"ls"}', "t2"), call(4, "b1", 'Bash {"command":"ls"}', "t2")];
    await send({ type: "opened", entries, prompts: [prompt] });
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(1);
    expect(screen.getAllByTestId("permission-card")).toHaveLength(1);
    // Opened, the card moves under its call; folded again, it is back under the fold.
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Show the run (1 entry)" })));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Show the run (2 entries)" })));
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(4);
    expect(screen.getAllByTestId("permission-card")).toHaveLength(1);
    await act(async () => fireEvent.press(screen.getAllByRole("button", { name: "Hide the run" })[0]!));
    expect(screen.getAllByTestId("permission-card")).toHaveLength(1);
    await send({ type: "permission_resolved", prompt: 1, resolution: "allowed" });
    expect(screen.queryAllByTestId("permission-card")).toHaveLength(0);
  });
});
