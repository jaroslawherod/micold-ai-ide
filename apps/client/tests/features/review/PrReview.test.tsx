// #2061 M5f2 T141: the review tools of the Changes view on a pull request, over the mock API: the
// marks, comments and drafts shown are the pull request's own, a comment is anchored on the head
// commit its diff was read at, and marks, send and Clear sent name the pull request.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type Location, type Project, type ReviewReading } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.setTimeout(20_000);

type Mock = ReturnType<typeof createMockApi>;
const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature/2", isDefault: false } as unknown as Location;
const HEAD = "ab".repeat(20);

async function settle() {
  await act(async () => {});
  await act(async () => {});
}
async function press(target: string | ReturnType<typeof screen.getByTestId>) {
  await fireEvent.press(typeof target === "string" ? screen.getByTestId(target) : target);
  await settle();
}
const row = (path: string) => screen.getAllByTestId("changed-file").find((r) => String(r.props.accessibilityLabel).startsWith(path))!;

/** Opens the worktree's Changes view on its pull request (#101) with `src/app.ts` selected. */
async function openPr(mock: Mock = createMockApi()) {
  const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, mock);
  await view;
  await settle();
  await press("changes-source-pr");
  await press(row("src/app.ts"));
  return mock;
}

describe("Reviewing a pull request in the Changes view (#2061 M5f2)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("comments on a line anchored on the head the diff was read at", async () => {
    const mock = createMockApi();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    await openPr(mock);
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "Why 2?");
    await press("comment-save");
    expect(editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", {
      kind: "add",
      path: "src/app.ts",
      side: "new",
      start: 2,
      end: 2,
      quote: ["run(2);"],
      text: "Why 2?",
      pr: { number: 101, headBranch: "feature/2", headCommit: HEAD },
    });
    expect(screen.getByTestId("review-comment")).toHaveTextContent(/Why 2\?/);
    expect(screen.getByTestId("review-drafts")).toHaveTextContent("1 draft comment");

    // The working tree shows none of the pull request's comments.
    await press("changes-source-worktree");
    expect(screen.getByTestId("review-drafts")).toHaveTextContent("No draft comments");
  });

  it("shows only the pull request's comments and drafts", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.editReview(project.daemonId, project.id, worktree.id, { kind: "add", path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: "on the tree" });
    await openPr(mock);
    expect(screen.queryByTestId("review-comment")).toBeNull();
    expect(screen.getByTestId("review-drafts")).toHaveTextContent("No draft comments");
  });

  it("marks a file of the pull request reviewed, apart from the working tree's mark", async () => {
    const mock = createMockApi();
    const setReviewed = jest.spyOn(mock.api.orchestrator, "setReviewed");
    await openPr(mock);
    expect(screen.getByTestId("review-progress")).toHaveTextContent("0 of 5 files reviewed");
    await press("review-mark");
    expect(setReviewed).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", "src/app.ts", true, 101);
    expect(screen.getByTestId("review-progress")).toHaveTextContent("1 of 5 files reviewed");
    await press("changes-source-worktree");
    expect(screen.getByTestId("review-progress")).toHaveTextContent("0 of 6 files reviewed");
  });

  it("sends the pull request's drafts, then clears its sent comments", async () => {
    const mock = createMockApi();
    const sendReview = jest.spyOn(mock.api.orchestrator, "sendReview");
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    await openPr(mock);
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "Why 2?");
    await press("comment-save");
    await press("review-send");
    expect(sendReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", 101);
    expect(screen.getByTestId("review-comment")).toHaveTextContent(/Sent/);
    await press("review-clear-sent");
    expect(editReview).toHaveBeenLastCalledWith("d1", "d1-p1", "d1-p1-l2", { kind: "clear_sent", pr: 101 });
    expect(screen.queryByTestId("review-comment")).toBeNull();
  });

  it("keeps the open file and its comment editor through a Refresh, even while the status re-read fails", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.reviewStatus.bind(mock.api.orchestrator);
    let fail = false;
    mock.api.orchestrator.reviewStatus = (...args): Promise<ReviewReading> => (fail ? Promise.reject(new ApiError("timeout")) : real(...args));
    await openPr(mock);
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "kept");
    fail = true;
    await press("changes-refresh");
    expect(screen.getByTestId("changes-pr-title")).toBeTruthy();
    expect(screen.getAllByTestId("changed-file")).toHaveLength(5);
    expect(screen.getByTestId("comment-input").props.value).toBe("kept");
  });

  it("anchors a comment on the head its line was read at, after a Refresh read a later head", async () => {
    const mock = createMockApi();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    const real = mock.api.orchestrator.prFileDiff.bind(mock.api.orchestrator);
    let later = false;
    mock.api.orchestrator.prFileDiff = async (...args) => {
      const read = await real(...args);
      return later ? { ...read, pr: { ...read.pr, headCommit: "cd".repeat(20) } } : read;
    };
    await openPr(mock);
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "on A");
    later = true;
    await press("changes-refresh");
    expect(screen.getByTestId("changes-pr-head")).toHaveTextContent("Diff read at commit cdcdcdc");
    await press("comment-save");
    expect(editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", expect.objectContaining({ kind: "add", pr: { number: 101, headBranch: "feature/2", headCommit: HEAD } }));
  });

  it("does not carry a comment editor from the working tree to the pull request's same file", async () => {
    const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, createMockApi());
    await view;
    await settle();
    await press(row("src/app.ts"));
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "tree");
    await press("changes-source-pr");
    await press(row("src/app.ts"));
    expect(screen.queryByTestId("comment-input")).toBeNull();
  });

  it("drops the working tree's refusal when the source changes", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.setReviewed = () => Promise.reject(new ApiError("refused", "busy"));
    const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, mock);
    await view;
    await settle();
    await press(row("src/app.ts"));
    await press("review-mark");
    expect(screen.getByTestId("review-error")).toBeTruthy();
    await press("changes-source-pr");
    expect(screen.queryByTestId("review-error")).toBeNull();
  });

  it("an editor opened again after a Refresh read a later head anchors on that head", async () => {
    const mock = createMockApi();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    const real = mock.api.orchestrator.prFileDiff.bind(mock.api.orchestrator);
    let later = false;
    mock.api.orchestrator.prFileDiff = async (...args) => {
      const read = await real(...args);
      return later ? { ...read, pr: { ...read.pr, headCommit: "cd".repeat(20) } } : read;
    };
    await openPr(mock);
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    later = true;
    await press("changes-refresh");
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "on B");
    await press("comment-save");
    expect(editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", expect.objectContaining({ kind: "add", pr: { number: 101, headBranch: "feature/2", headCommit: "cd".repeat(20) } }));
  });

  it("a save that answers after the user left its source leaves the other source's editor open", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.editReview.bind(mock.api.orchestrator);
    let finish: (() => void) | undefined;
    mock.api.orchestrator.editReview = (...args) => new Promise((resolve, reject) => (finish = () => void real(...args).then(resolve, reject)));
    await openPr(mock);
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "on the PR");
    await press("comment-save");
    await press("changes-source-worktree");
    await press(row("src/app.ts"));
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    expect(screen.getByTestId("comment-input")).toBeTruthy();
    await act(async () => finish!());
    await settle();
    expect(screen.getByTestId("comment-input")).toBeTruthy();
    // The save itself went through: the pull request shows its draft.
    await press("changes-source-pr");
    await press(row("src/app.ts"));
    expect(screen.getByTestId("review-comment")).toHaveTextContent(/on the PR/);
  });

  it("does not carry a comment editor to another location's same file", async () => {
    const other = { id: "d1-p1-l3", projectId: "d1-p1", name: "feat3", branch: "feature/3", isDefault: false } as unknown as Location;
    const { view, rerender } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, createMockApi());
    await view;
    await settle();
    await press(row("src/app.ts"));
    await press(screen.getByRole("button", { name: "Comment on new line 2" }));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "here");
    await rerender(<ChangesView project={project} location={other} onClose={jest.fn()} />);
    await settle();
    await press(row("src/app.ts"));
    expect(screen.queryByTestId("comment-input")).toBeNull();
  });
});
