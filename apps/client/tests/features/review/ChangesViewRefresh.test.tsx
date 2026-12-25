// #2098 T033 (US3): Refresh re-reads the list, header and open diff; an offline daemon keeps the last
// list marked stale; each refusal reason has its own message; a refused project read says so as the
// other project reads do.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type ChangeList, type FileDiff, type Location, type Project } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { changesErrorKey } from "../../../src/features/review/useChanges";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.setTimeout(20_000);

type Mock = ReturnType<typeof createMockApi>;
const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const location = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature", isDefault: false } as unknown as Location;
const file = (path: string, added = 1) => ({ path, status: "modified", added, removed: 0, untracked: false, binary: false, large: false }) as never;
const listOf = (files: unknown[], ahead = 0): ChangeList => ({ branch: "feature", base: { kind: "merge_base", branch: "main" }, ahead, behind: 0, files, total: files.length, omitted: 0 }) as unknown as ChangeList;
const flush = async () => {
  await act(async () => {});
  await act(async () => {});
};

async function open(mock: Mock) {
  const { view } = renderWithApi(<ChangesView project={project} location={location} onClose={() => {}} />, mock);
  await view;
  await flush();
}

/** A mock whose next list answer is whatever `answers` holds next. */
function sequence(mock: Mock, answers: (ChangeList | ApiError)[]) {
  let i = 0;
  mock.api.orchestrator.listChanges = async () => {
    const a = answers[Math.min(i++, answers.length - 1)]!;
    if (a instanceof ApiError) throw a;
    return a;
  };
}

const refresh = async () => {
  await fireEvent.press(screen.getByTestId("changes-refresh"));
  await flush();
};

describe("ChangesView Refresh and failures (#2098 US3)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("re-reads the list, the header and the open diff", async () => {
    const mock = createMockApi();
    sequence(mock, [listOf([file("a.ts")], 1), listOf([file("a.ts", 5), file("b.ts")], 3)]);
    const diffs: string[] = [];
    mock.api.orchestrator.fileDiff = async (_d, _p, _l, f) => (diffs.push(f.path), { kind: "text", hunks: [] }) as FileDiff;
    // The view opens on the first file (2174 FR-030).
    await open(mock);
    expect(screen.getByTestId("changes-ahead-behind")).toHaveTextContent("1 ahead, 0 behind");
    await refresh();
    expect(screen.getByTestId("changes-ahead-behind")).toHaveTextContent("3 ahead, 0 behind");
    expect(screen.getAllByTestId("changed-file")).toHaveLength(2);
    expect(diffs).toEqual(["a.ts", "a.ts"]);
  });

  it("deselects a file that no longer changed, with a note", async () => {
    const mock = createMockApi();
    sequence(mock, [listOf([file("a.ts"), file("b.ts")]), listOf([file("b.ts")])]);
    mock.api.orchestrator.fileDiff = async () => ({ kind: "text", hunks: [] }) as FileDiff;
    await open(mock);
    await fireEvent.press(screen.getAllByTestId("changed-file")[0]!);
    await flush();
    await refresh();
    expect(screen.getByTestId("changes-dropped")).toHaveTextContent("a.ts no longer has changes and was deselected.");
    expect(screen.getByText("Select a file to see its diff.")).toBeTruthy();
    await fireEvent.press(screen.getAllByTestId("changed-file")[0]!);
    await flush();
    expect(screen.queryByTestId("changes-dropped")).toBeNull();
  });

  it("keeps the last list marked stale while the daemon is offline, and clears it when back", async () => {
    const mock = createMockApi();
    sequence(mock, [listOf([file("a.ts")]), new ApiError("daemon_unreachable"), listOf([file("a.ts")])]);
    await open(mock);
    await refresh();
    expect(screen.getByTestId("changes-stale")).toHaveTextContent("The daemon is offline. This is the last list read and may be out of date.", { exact: false });
    expect(screen.getAllByTestId("changed-file")).toHaveLength(1);
    await refresh();
    expect(screen.queryByTestId("changes-stale")).toBeNull();
  });

  it("says the daemon is offline when there is no list yet", async () => {
    const mock = createMockApi();
    sequence(mock, [new ApiError("daemon_unreachable")]);
    await open(mock);
    expect(screen.getByTestId("changes-failed")).toHaveTextContent("The daemon is offline: the changes cannot be read.", { exact: false });
  });

  it.each([
    [new ApiError("not_found"), "this location no longer exists."],
    [new ApiError("refused", "not_a_repository"), "this location is not a git repository."],
    [new ApiError("refused", "worktree_dir_gone"), "the worktree's directory was removed."],
    [new ApiError("refused", "git_failed"), "a git command failed on the daemon."],
    [new ApiError("timeout"), "the daemon took too long to answer."],
  ])("shows its own message for %s", async (err, text) => {
    const mock = createMockApi();
    sequence(mock, [err]);
    await open(mock);
    expect(screen.getByTestId("changes-failed")).toHaveTextContent(`Changes could not be read: ${text}`, { exact: false });
  });

  it("shows the standard refusal to a user without access to the project", async () => {
    const mock = createMockApi();
    sequence(mock, [new ApiError("refused", "not_authorized")]);
    await open(mock);
    expect(screen.getByTestId("changes-failed")).toHaveTextContent("Changes could not be read: You may not use this daemon.", { exact: false });
  });

  it("words an invalid path, an offline diff and anything else", () => {
    expect(changesErrorKey(new ApiError("refused", "invalid_path"))).toBe("changes.reason.invalidPath");
    expect(changesErrorKey(new ApiError("daemon_unreachable"))).toBe("changes.reason.offline");
    expect(changesErrorKey(new Error("x"))).toBe("error.unavailable");
  });

  it("keeps Show anyway for the open file across a Refresh (review A F1)", async () => {
    const mock = createMockApi();
    sequence(mock, [listOf([file("big.json")]), listOf([file("big.json", 9)])]);
    const calls: unknown[] = [];
    mock.api.orchestrator.fileDiff = async (_d, _p, _l, f, options) => {
      calls.push(options?.forceLarge === true);
      return (options?.forceLarge ? { kind: "text", hunks: [] } : { kind: "too_large", added: 9000, removed: 0 }) as FileDiff;
    };
    // The view opens on the first file (2174 FR-030).
    await open(mock);
    await fireEvent.press(screen.getByTestId("diff-show-anyway"));
    await flush();
    await refresh();
    expect(calls).toEqual([false, true, true]);
    expect(screen.queryByTestId("diff-show-anyway")).toBeNull();
  });

  it("re-reads the PR and CI badge on Refresh (review A F2)", async () => {
    const mock = createMockApi();
    sequence(mock, [listOf([file("a.ts")])]);
    let reads = 0;
    mock.api.orchestrator.reviewStatus = async () => (reads++, { pullRequests: false, issues: false, rows: new Map() });
    await open(mock);
    const before = reads;
    await refresh();
    expect(reads).toBe(before + 1);
  });

  it("keeps the last list beside the reason when a Refresh times out (review A F3)", async () => {
    const mock = createMockApi();
    sequence(mock, [listOf([file("a.ts")]), new ApiError("timeout")]);
    await open(mock);
    await refresh();
    expect(screen.getAllByTestId("changed-file")).toHaveLength(1);
    expect(screen.getByTestId("changes-failed")).toHaveTextContent("Changes could not be read: the daemon took too long to answer.", { exact: false });
    expect(screen.queryByTestId("changes-stale")).toBeNull();
  });

  it("marks the open diff stale too while the daemon is offline (review A F4)", async () => {
    const mock = createMockApi();
    sequence(mock, [listOf([file("a.ts")]), new ApiError("daemon_unreachable")]);
    mock.api.orchestrator.fileDiff = async () => ({ kind: "text", hunks: [] }) as FileDiff;
    await open(mock);
    await fireEvent.press(screen.getAllByTestId("changed-file")[0]!);
    await flush();
    await refresh();
    expect(screen.getByTestId("changes-diff-stale")).toHaveTextContent("This diff was read before the daemon went offline and may be out of date.");
  });

  it("drops a superseded list and diff answer and clears the selection when the location changes (TDD F3)", async () => {
    const mock = createMockApi();
    const lists: ((v: ChangeList) => void)[] = [];
    const diffs: ((v: FileDiff) => void)[] = [];
    let first = true;
    mock.api.orchestrator.listChanges = () => {
      if (first) return (first = false), Promise.resolve(listOf([file("a.ts")]));
      return new Promise<ChangeList>((resolve) => lists.push(resolve));
    };
    mock.api.orchestrator.fileDiff = () => new Promise<FileDiff>((resolve) => diffs.push(resolve));
    const other = { ...location, id: "d1-p1-l3", name: "other" } as unknown as Location;
    const { view, rerender } = renderWithApi(<ChangesView project={project} location={location} onClose={() => {}} />, mock);
    await view;
    await flush();
    // a.ts is open: the view opened on it (2174 FR-030); its diff answer is held.
    await fireEvent.press(screen.getByTestId("changes-refresh"));
    await flush();
    await rerender(<ChangesView project={project} location={other} onClose={() => {}} />);
    await flush();
    diffs[0]!({ kind: "text", hunks: [] } as FileDiff);
    lists[0]!(listOf([file("stale.ts")]));
    await flush();
    expect(screen.queryAllByTestId("changed-file")).toHaveLength(0);
    lists[1]!(listOf([file("x.ts"), file("y.ts")]));
    await flush();
    expect(screen.getAllByTestId("changed-file")).toHaveLength(2);
    expect(screen.queryByText("stale.ts")).toBeNull();
    // The new location opens on its own first file; a.ts's late diff answer was dropped.
    expect(screen.getByTestId("changes-diff").props.accessibilityLabel).toBe("Diff of x.ts");
    expect(screen.getByText("Loading the diff…")).toBeTruthy();
    expect(diffs).toHaveLength(2);
  });

  it("forgets Show anyway once another file was selected (TDD F3, FR-005)", async () => {
    const mock = createMockApi();
    sequence(mock, [listOf([file("big.json"), file("b.ts")])]);
    const calls: [string, boolean][] = [];
    mock.api.orchestrator.fileDiff = async (_d, _p, _l, f, options) => {
      calls.push([f.path, options?.forceLarge === true]);
      return (options?.forceLarge ? { kind: "text", hunks: [] } : { kind: "too_large", added: 9000, removed: 0 }) as FileDiff;
    };
    // The view opens on the first file (2174 FR-030).
    await open(mock);
    await fireEvent.press(screen.getByTestId("diff-show-anyway"));
    await flush();
    await fireEvent.press(screen.getAllByTestId("changed-file")[1]!);
    await flush();
    await fireEvent.press(screen.getAllByTestId("changed-file")[0]!);
    await flush();
    await refresh();
    expect(calls).toEqual([["big.json", false], ["big.json", true], ["b.ts", false], ["big.json", false], ["big.json", false]]);
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    const mock = createMockApi();
    sequence(mock, [listOf([file("a.ts")]), new ApiError("daemon_unreachable")]);
    await open(mock);
    expect(screen.getByTestId("changes-refresh")).toHaveProp("accessibilityLabel", "Odczytaj zmiany ponownie");
    await refresh();
    expect(screen.getByTestId("changes-stale")).toHaveTextContent("Demon jest offline. To ostatnio odczytana lista i może być nieaktualna.", { exact: false });
  });
});
