// #2061 M5f1 T137: line comments in the Changes view's diff over the mock API: a comment button per
// line opens an editor under it, Save adds a draft on that line's side and number with its text as
// the quote, the file's comments show under their line with status and reply, a draft is edited and
// deleted, and a comment whose line is not in the diff is listed above the hunks.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import type { Location, Project, ReviewComment } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.setTimeout(20_000);

type Mock = ReturnType<typeof createMockApi>;
const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature", isDefault: false } as unknown as Location;

async function settle() {
  await act(async () => {});
  await act(async () => {});
}
async function open(mock: Mock = createMockApi(), path = "src/app.ts") {
  const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, mock);
  await view;
  await settle();
  const row = screen.getAllByTestId("changed-file").find((r) => within(r).queryByText(path) !== null)!;
  await fireEvent.press(row);
  await settle();
  return mock;
}
const comment = (over: Partial<ReviewComment>): ReviewComment => ({ id: "c1", path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: "t", status: "draft", ...over });

async function write(lineLabel: string, text: string) {
  await fireEvent.press(screen.getByLabelText(lineLabel));
  await fireEvent.changeText(screen.getByTestId("comment-input"), text);
  await fireEvent.press(screen.getByTestId("comment-save"));
  await settle();
}

describe("Line comments in the Changes view (#2061 M5f1)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("adds a comment on an added line and shows it under that line as a draft", async () => {
    const mock = await open();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    await write("Comment on new line 2", "Why 2?");
    expect(editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", { kind: "add", path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: "Why 2?" });
    const shown = screen.getByTestId("review-comment");
    expect(shown).toHaveTextContent(/Draft/);
    expect(shown).toHaveTextContent(/Why 2\?/);
    expect(screen.queryByTestId("comment-input")).toBeNull();
  });

  it("comments a removed line on the old side, by its old number", async () => {
    const mock = await open();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    await write("Comment on old line 2", "Keep 1");
    expect(editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", expect.objectContaining({ side: "old", start: 2, end: 2, quote: ["run(1);"] }));
  });

  it("does not save a blank comment, and Cancel closes the editor", async () => {
    await open();
    await fireEvent.press(screen.getByLabelText("Comment on new line 2"));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "   ");
    expect(screen.getByTestId("comment-save")).toBeDisabled();
    await fireEvent.press(screen.getByTestId("comment-cancel"));
    expect(screen.queryByTestId("comment-input")).toBeNull();
  });

  it("edits and deletes a draft", async () => {
    await open();
    await write("Comment on new line 2", "first");
    await fireEvent.press(screen.getByTestId("comment-edit"));
    expect(screen.getByTestId("comment-input").props.value).toBe("first");
    await fireEvent.changeText(screen.getByTestId("comment-input"), "second");
    await fireEvent.press(screen.getByTestId("comment-save"));
    await settle();
    expect(screen.getByTestId("review-comment")).toHaveTextContent(/second/);
    await fireEvent.press(screen.getByTestId("comment-delete"));
    await settle();
    expect(screen.queryByTestId("review-comment")).toBeNull();
  });

  it("shows a sent comment's status and reply, without edit or delete", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => ({ comments: [comment({ status: "answered", reply: "Done in 3f2" })], sending: false, marks: [] });
    await open(mock);
    const shown = screen.getByTestId("review-comment");
    expect(shown).toHaveTextContent(/Answered/);
    expect(shown).toHaveTextContent(/Reply: Done in 3f2/);
    expect(screen.queryByTestId("comment-edit")).toBeNull();
    expect(screen.queryByTestId("comment-delete")).toBeNull();
  });

  it("lists a comment whose line is not in the diff above the hunks, and leaves out other files and pull requests", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => ({
      comments: [comment({ id: "c1", start: 40, end: 40, text: "far away" }), comment({ id: "c2", path: "docs/guide.md", text: "other file" }), comment({ id: "c3", pr: 7, text: "on the PR" })],
      sending: false,
      marks: [],
    });
    await open(mock);
    const off = screen.getByTestId("comments-off-diff");
    expect(off).toHaveTextContent(/Comments on lines not in this diff/);
    expect(within(off).getByTestId("review-comment")).toHaveTextContent(/new line 40/);
    expect(screen.getAllByTestId("review-comment")).toHaveLength(1);
  });

  it("lists a comment whose line now reads otherwise off the diff, not under that line", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => ({ comments: [comment({ quote: ["run(9);"], text: "moved" })], sending: false, marks: [] });
    await open(mock);
    expect(within(screen.getByTestId("comments-off-diff")).getByTestId("review-comment")).toHaveTextContent(/moved/);
  });

  it("keeps an editor open, with its text, while a Refresh re-reads the diff", async () => {
    const mock = await open();
    const real = mock.api.orchestrator.fileDiff.bind(mock.api.orchestrator);
    let finish: (() => void) | undefined;
    mock.api.orchestrator.fileDiff = (...args) => new Promise((resolve, reject) => (finish = () => void real(...args).then(resolve, reject)));
    await fireEvent.press(screen.getByLabelText("Comment on new line 2"));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "half written");
    await fireEvent.press(screen.getByTestId("changes-refresh"));
    await settle();
    expect(finish).toBeDefined();
    expect(screen.getByTestId("comment-input").props.value).toBe("half written");
    await act(async () => finish!());
    await settle();
    expect(screen.getByTestId("comment-input").props.value).toBe("half written");
  });

  it("closes only the editor whose comment was saved", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.editReview.bind(mock.api.orchestrator);
    let finish: (() => void) | undefined;
    mock.api.orchestrator.editReview = (...args) => new Promise((resolve, reject) => (finish = () => void real(...args).then(resolve, reject)));
    await open(mock);
    await fireEvent.press(screen.getByLabelText("Comment on new line 2"));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "first");
    await fireEvent.press(screen.getByTestId("comment-save"));
    await fireEvent.press(screen.getByLabelText("Comment on new line 1"));
    await act(async () => finish!());
    await settle();
    // Typing waits for the save (the editor is read-only while a write runs); the line-1 editor stays open.
    await fireEvent.changeText(screen.getByTestId("comment-input"), "second, unsaved");
    expect(screen.getByTestId("comment-input").props.value).toBe("second, unsaved");
    expect(screen.getByTestId("review-comment")).toHaveTextContent(/first/);
  });

  it("keeps a new comment's editor, with its text, when a Refresh moves its line, and saves it on the line it was opened on", async () => {
    const mock = await open();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    await fireEvent.press(screen.getByLabelText("Comment on new line 2"));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "still here");
    mock.api.orchestrator.fileDiff = async () => ({
      kind: "text",
      hunks: [{ oldStart: 1, oldLen: 1, newStart: 1, newLen: 2, section: "", lines: [{ kind: "added", new: 1, text: "// header" }, { kind: "added", new: 2, text: "run(3);" }], oldNoNewline: false, newNoNewline: false }],
    });
    await fireEvent.press(screen.getByTestId("changes-refresh"));
    await settle();
    const off = screen.getByTestId("comments-off-diff");
    expect(within(off).getByTestId("comment-input").props.value).toBe("still here");
    await fireEvent.press(within(off).getByTestId("comment-save"));
    await settle();
    expect(editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", expect.objectContaining({ kind: "add", start: 2, quote: ["run(2);"], text: "still here" }));
    expect(screen.queryByTestId("comment-input")).toBeNull();
  });

  it("keeps a draft's edit, with its text, when a re-read moves the comment off the diff", async () => {
    const mock = createMockApi();
    let quote = "run(2);";
    mock.api.orchestrator.getReview = async () => ({ comments: [comment({ quote: [quote], text: "old" })], sending: false, marks: [] });
    await open(mock);
    await fireEvent.press(screen.getByTestId("comment-edit"));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "being edited");
    quote = "run(9);";
    await fireEvent.press(screen.getByTestId("changes-refresh"));
    await settle();
    expect(within(screen.getByTestId("comments-off-diff")).getByTestId("comment-input").props.value).toBe("being edited");
  });

  it("still shows the diff loading after Show anyway: only a Refresh keeps the open diff", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.fileDiff.bind(mock.api.orchestrator);
    mock.api.orchestrator.fileDiff = (d, p, l, f, o) => (o?.forceLarge ? new Promise(() => {}) : real(d, p, l, f, o));
    await open(mock, "data/big.json");
    await fireEvent.press(screen.getByTestId("diff-show-anyway"));
    await settle();
    expect(screen.getByText("Loading the diff…")).toBeTruthy();
    expect(screen.queryByTestId("diff-show-anyway")).toBeNull();
  });

  it("keeps a new comment's text when Show anyway reads a diff that a Refresh made too large", async () => {
    const mock = await open();
    await fireEvent.press(screen.getByLabelText("Comment on new line 2"));
    await fireEvent.changeText(screen.getByTestId("comment-input"), "keep me");
    const real = mock.api.orchestrator.fileDiff.bind(mock.api.orchestrator);
    let finish: (() => void) | undefined;
    mock.api.orchestrator.fileDiff = (d, p, l, f, o) =>
      o?.forceLarge ? new Promise((resolve, reject) => (finish = () => void real(d, p, l, f, o).then(resolve, reject))) : Promise.resolve({ kind: "too_large", added: 9000, removed: 1 });
    await fireEvent.press(screen.getByTestId("changes-refresh"));
    await settle();
    expect(within(screen.getByTestId("comments-off-diff")).getByTestId("comment-input").props.value).toBe("keep me");
    await fireEvent.press(screen.getByTestId("diff-show-anyway"));
    await settle();
    expect(screen.getByText("Loading the diff…")).toBeTruthy();
    await act(async () => finish!());
    await settle();
    expect(screen.getByTestId("comment-input").props.value).toBe("keep me");
  });

  it("closes a draft's editor once a re-read shows it sent", async () => {
    const mock = createMockApi();
    let status: ReviewComment["status"] = "draft";
    mock.api.orchestrator.getReview = async () => ({ comments: [comment({ status })], sending: false, marks: [] });
    await open(mock);
    await fireEvent.press(screen.getByTestId("comment-edit"));
    expect(screen.getByTestId("comment-input")).toBeTruthy();
    status = "sent";
    await fireEvent.press(screen.getByTestId("changes-refresh"));
    await settle();
    expect(screen.queryByTestId("comment-input")).toBeNull();
    expect(screen.getByTestId("review-comment")).toHaveTextContent(/Sent/);
  });

  it("matches a CRLF file's quote to its line", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => ({ comments: [comment({ quote: ["run(2);\r"] })], sending: false, marks: [] });
    await open(mock);
    expect(screen.queryByTestId("comments-off-diff")).toBeNull();
    expect(screen.getByTestId("review-comment")).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    expect(screen.getByLabelText("Skomentuj nowy wiersz 2")).toBeTruthy();
  });
});

describe("A comment on a range of lines (#2061 M5f3)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("widens the open comment to the line Shift is held on, and adds it with the whole range quoted", async () => {
    const mock = await open();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    await fireEvent.press(screen.getByLabelText("Comment on new line 1"));
    await fireEvent.press(screen.getByLabelText("Comment on new line 3"), { shiftKey: true });
    await settle();
    expect(screen.getByTestId("comment-editor-range")).toHaveTextContent("new lines 1–3");
    await fireEvent.changeText(screen.getByTestId("comment-input"), "whole block");
    await fireEvent.press(screen.getByTestId("comment-save"));
    await settle();
    expect(editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", { kind: "add", path: "src/app.ts", side: "new", start: 1, end: 3, quote: ["import { run } from './run';", "run(2);", ""], text: "whole block" });
    expect(screen.getByTestId("review-comment")).toHaveTextContent(/new lines 1–3/);
  });

  it("starts afresh on another side, or without Shift, keeping nothing of the first line", async () => {
    await open();
    await fireEvent.press(screen.getByLabelText("Comment on new line 1"));
    await fireEvent.press(screen.getByLabelText("Comment on old line 2"), { shiftKey: true });
    await settle();
    expect(screen.queryByTestId("comment-editor-range")).toBeNull();
    expect(screen.getAllByTestId("comment-editor")).toHaveLength(1);
    await fireEvent.press(screen.getByLabelText("Comment on new line 3"));
    await settle();
    expect(screen.queryByTestId("comment-editor-range")).toBeNull();
  });

  it("quotes a range as the diff reads now when the editor was opened before a Refresh (review A F3)", async () => {
    const mock = await open();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    await fireEvent.press(screen.getByLabelText("Comment on new line 1"));
    await fireEvent.press(screen.getByLabelText("Comment on new line 3"), { shiftKey: true });
    await fireEvent.changeText(screen.getByTestId("comment-input"), "x");
    mock.api.orchestrator.fileDiff = async () => ({
      kind: "text",
      hunks: [
        {
          oldStart: 1,
          oldLen: 3,
          newStart: 1,
          newLen: 3,
          section: "",
          oldNoNewline: false,
          newNoNewline: false,
          lines: [
            { kind: "context", old: 1, new: 1, text: "import { run } from './run';" },
            { kind: "added", new: 2, text: "run(3);" },
            { kind: "context", old: 3, new: 3, text: "" },
          ],
        },
      ],
    });
    await fireEvent.press(screen.getByTestId("changes-refresh"));
    await settle();
    await fireEvent.press(screen.getByTestId("comment-save"));
    await settle();
    expect(editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", expect.objectContaining({ kind: "add", start: 1, end: 3, quote: ["import { run } from './run';", "run(3);", ""] }));
  });
});
