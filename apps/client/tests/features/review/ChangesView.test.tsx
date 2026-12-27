// #2098 T021, T028, T025: the Changes view's header, list and diff states over the mock API, and
// the action that opens it from a location row.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type ChangeList, type FileDiff, type Location, type Project } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { WorktreeRowContent as LocationRow } from "../../../src/features/platform/sidebar/LocationRow";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.setTimeout(20_000);

type Mock = ReturnType<typeof createMockApi>;
async function open(mock: Mock, which: "worktree" | "root" = "worktree") {
  const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
  const location = (which === "root" ? { id: "d1-p1-l1", projectId: "d1-p1", name: "Default", branch: "main", isDefault: true } : { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature", isDefault: false }) as unknown as Location;
  const onClose = jest.fn();
  const { view } = renderWithApi(<ChangesView project={project} location={location} onClose={onClose} />, mock);
  await view;
  await act(async () => {});
  await act(async () => {});
  return { onClose };
}
const stubList = (mock: Mock, list: Partial<ChangeList>) => {
  mock.api.orchestrator.listChanges = async () => ({ base: { kind: "head" }, files: [], total: 0, omitted: 0, ...list });
};

describe("ChangesView (#2098)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the header of a worktree: branch, base, ahead and behind, and the PR badge", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.reviewStatus = async () => ({ pullRequests: true, issues: false, rows: new Map([["d1-p1-l2" as never, { pullRequest: { number: 7, title: "T", url: "u", state: "open", checks: "passing", review: "none", conflict: false } }]]) });
    await open(mock);
    expect(screen.getByTestId("changes-branch")).toHaveTextContent("Branch feature");
    expect(screen.getByTestId("changes-base")).toHaveTextContent("compared with main");
    expect(screen.getByTestId("changes-ahead-behind")).toHaveTextContent("2 ahead, 1 behind");
    expect(screen.getByTestId("review-pr")).toHaveTextContent(/PR #7/);
    expect(screen.getAllByTestId("changed-file")).toHaveLength(6);
  });

  it("shows the root against HEAD, with no ahead or behind", async () => {
    await open(createMockApi(), "root");
    expect(screen.getByTestId("changes-base")).toHaveTextContent("uncommitted changes against HEAD");
    expect(screen.queryByTestId("changes-ahead-behind")).toBeNull();
    expect(screen.getAllByTestId("changed-file")).toHaveLength(1);
  });

  it("words an unknown base and a detached HEAD", async () => {
    const mock = createMockApi();
    stubList(mock, { base: { kind: "unknown", reason: "no_default_branch" }, files: [] });
    await open(mock);
    expect(screen.getByTestId("changes-base")).toHaveTextContent("base branch unknown, compared with HEAD");
    expect(screen.getByTestId("changes-branch")).toHaveTextContent("No branch (detached)");
    expect(screen.getByText("No changes.")).toBeTruthy();
  });

  it("says PR status is off and shows a refused status read", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.reviewStatus = async () => ({ pullRequests: false, issues: false, rows: new Map() });
    await open(mock);
    expect(screen.getByTestId("review-off")).toHaveTextContent("PR status off");
    const failing = createMockApi();
    failing.api.orchestrator.reviewStatus = () => Promise.reject(new ApiError("refused", "gh_missing"));
    await act(async () => {});
    await open(failing);
    expect(screen.getAllByTestId("review-failed").length).toBeGreaterThan(0);
  });

  it("shows loading, then a translated failure", async () => {
    const mock = createMockApi();
    let reject: (e: unknown) => void = () => {};
    mock.api.orchestrator.listChanges = () => new Promise((_, r) => (reject = r));
    await open(mock);
    expect(screen.getByText("Loading changes…")).toBeTruthy();
    await act(async () => reject(new ApiError("daemon_unreachable")));
    expect(screen.getByText("The daemon is offline: the changes cannot be read.")).toBeTruthy();
  });

  it("selects a file, shows its diff, and drops a late answer for a deselected file", async () => {
    const mock = createMockApi();
    const pending: Record<string, (d: FileDiff) => void> = {};
    mock.api.orchestrator.fileDiff = (_d, _p, _l, file) => new Promise((r) => (pending[file.path] = r));
    await open(mock);
    // It opens on the first file (2174 FR-030), whose diff is being read.
    expect(Object.keys(pending)).toEqual(["docs/guide.md"]);
    expect(screen.getByText("Loading the diff…")).toBeTruthy();
    const rows = screen.getAllByTestId("changed-file");
    await fireEvent.press(rows[2]!); // src/app.ts
    await fireEvent.press(rows[3]!); // src/gone.ts
    expect(screen.getByText("Loading the diff…")).toBeTruthy();
    await act(async () => pending["src/app.ts"]!({ kind: "text", hunks: [] }));
    expect(screen.getByText("Loading the diff…")).toBeTruthy();
    await act(async () => pending["src/gone.ts"]!({ kind: "binary" }));
    expect(screen.getByTestId("diff-note")).toHaveTextContent(/^Binary file/);
  });

  it("asks for the renamed file's old path, and for a large diff only on request", async () => {
    const mock = createMockApi();
    const calls: unknown[] = [];
    const real = mock.api.orchestrator.fileDiff;
    mock.api.orchestrator.fileDiff = (d, p, l, file, options) => {
      calls.push([file, options]);
      return real(d, p, l, file, options);
    };
    await open(mock);
    const rows = screen.getAllByTestId("changed-file");
    await fireEvent.press(rows[1]!);
    await act(async () => {});
    // calls[0] is the first file, opened with the view (2174 FR-030).
    expect(calls[1]).toEqual([{ path: "lib/renamed.ts", from: "lib/old.ts" }, undefined]);
    await fireEvent.press(rows[5]!);
    await act(async () => {});
    expect(screen.getByTestId("diff-note")).toHaveTextContent(/^This diff is large/);
    await fireEvent.press(screen.getByTestId("diff-show-anyway"));
    await act(async () => {});
    expect(calls[3]).toEqual([{ path: "data/big.json" }, { forceLarge: true }]);
    expect(screen.getAllByTestId("diff-hunk")).toHaveLength(1);
  });

  it("shows a message when a diff fails", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.fileDiff = () => Promise.reject(new ApiError("refused", "git_failed"));
    await open(mock);
    await fireEvent.press(screen.getAllByTestId("changed-file")[0]!);
    await act(async () => {});
    expect(screen.getByText("The diff could not be read: a git command failed on the daemon.")).toBeTruthy();
  });

  it("closes", async () => {
    const { onClose } = await open(createMockApi());
    await fireEvent.press(screen.getByTestId("changes-close"));
    expect(onClose).toHaveBeenCalled();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open(createMockApi());
    expect(screen.getByTestId("changes-base")).toHaveTextContent("porównano z main");
  });
});

describe("the Changes action on a location row (#2098 T025)", () => {
  const project = { id: "p", daemonId: "d", name: "app" } as unknown as Project;
  const location = { id: "l", projectId: "p", name: "feat", branch: "b", isDefault: false } as unknown as Location;
  const row = { key: "l" as never, location, project, sessions: [] };
  beforeEach(() => localeStore.getState().setLocale("en"));
  const props = { row, stale: false };

  it("opens the view for the row, and is absent while stale or without a handler", async () => {
    const onOpenChanges = jest.fn();
    const { view, rerender } = renderWithApi(<LocationRow {...props} onOpenChanges={onOpenChanges} />);
    await view;
    await fireEvent.press(screen.getByTestId("location-changes"));
    expect(onOpenChanges).toHaveBeenCalledWith(row);
    expect(screen.getByLabelText("Show changes of feat")).toBeTruthy();
    await rerender(<LocationRow {...props} stale onOpenChanges={onOpenChanges} />);
    expect(screen.queryByTestId("location-changes")).toBeNull();
    await rerender(<LocationRow {...props} />);
    expect(screen.queryByTestId("location-changes")).toBeNull();
  });
});
