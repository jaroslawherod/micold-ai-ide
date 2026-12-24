// #2061 M5f3 T144-T146: the review drawer of the Changes view over the mock API: every comment of the
// location across files and sources, Open going to a comment's file (and its pull request), a sent
// comment marked applied or answered by hand, and a source's drafts discarded after a second press.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type Location, type Project, type ReviewComment } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.setTimeout(20_000);

type Mock = ReturnType<typeof createMockApi>;
const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature/2", isDefault: false } as unknown as Location;
const comment = (id: string, over: Partial<ReviewComment> = {}): ReviewComment => ({ id, path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: `text ${id}`, status: "draft", ...over });

async function settle() {
  await act(async () => {});
  await act(async () => {});
}
async function press(target: string | ReturnType<typeof screen.getByTestId>) {
  await fireEvent.press(typeof target === "string" ? screen.getByTestId(target) : target);
  await settle();
}
/** The mock holding `comments` as the location's review, the view open with the drawer shown. */
async function open(comments: ReviewComment[], mock: Mock = createMockApi()) {
  const real = mock.api.orchestrator.getReview.bind(mock.api.orchestrator);
  let held = comments;
  mock.api.orchestrator.getReview = async (...args) => ({ ...(await real(...args)), comments: held });
  mock.api.orchestrator.editReview = jest.fn(async (_d, _p, _l, edit) => {
    if (edit.kind === "mark") held = held.map((c) => (c.id === edit.id ? { ...c, status: edit.outcome, ...(edit.note === "" ? {} : { reply: edit.note }) } : c));
    if (edit.kind === "discard_pending") held = held.filter((c) => c.status !== "draft" || c.pr !== edit.pr);
    return { comments: held, sending: false, marks: [] };
  });
  const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, mock);
  await view;
  await settle();
  await press("review-drawer-toggle");
  return mock;
}
const row = (path: string) => screen.getAllByTestId("changed-file").find((r) => String(r.props.accessibilityLabel).startsWith(path))!;

describe("The review drawer (#2061 M5f3)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists every comment of the location by source and file, and counts them on its button", async () => {
    await open([comment("a"), comment("b", { path: "docs/guide.md", start: 1, end: 3, quote: ["x", "y", "z"], status: "sent", reply: "done" }), comment("c", { pr: 101 })]);
    expect(screen.getByTestId("review-drawer-toggle")).toHaveTextContent("Comments (3)");
    expect(screen.getAllByTestId("drawer-source").map((s) => within(s).getAllByText(/Working tree|Pull request #101/)[0]!.props.children)).toEqual(["Working tree", "Pull request #101"]);
    expect(screen.getAllByTestId("drawer-path").map((p) => p.props.children)).toEqual(["docs/guide.md", "src/app.ts", "src/app.ts"]);
    expect(screen.getAllByTestId("drawer-comment")).toHaveLength(3);
    // The drawer's card; the open diff (docs/guide.md, the first file: 2174 FR-030) may show the comment too.
    const card = screen.getAllByTestId("drawer-comment")[0]!;
    expect(within(card).getByText(/new lines 1–3/)).toBeTruthy();
    expect(within(card).getByText("Reply: done")).toBeTruthy();
  });

  it("opens a comment's file at its line and marks its card", async () => {
    await open([comment("a", { path: "src/app.ts" })]);
    await press("drawer-open");
    expect(row("src/app.ts").props.accessibilityState?.selected ?? row("src/app.ts").props["aria-selected"]).toBeTruthy();
    expect(screen.getByTestId("changes-diff")).toHaveTextContent(/run\(2\);/);
    expect(within(screen.getByTestId("changes-diff")).getByTestId("review-comment")).toHaveTextContent(/text a/);
  });

  it("opens a pull request's comment on that pull request", async () => {
    await open([comment("p", { pr: 101, text: "on the pr" })]);
    await press("drawer-open");
    expect(screen.getByTestId("changes-pr-title")).toHaveTextContent(/Pull request #101/);
    expect(within(screen.getByTestId("changes-diff")).getByTestId("review-comment")).toHaveTextContent(/on the pr/);
  });

  it("names a file that is no longer changed", async () => {
    await open([comment("gone", { path: "removed/long-ago.ts" })]);
    await press("drawer-open");
    expect(screen.getByTestId("drawer-missing")).toHaveTextContent("removed/long-ago.ts is no longer among the changed files.");
  });

  it("cannot open another pull request's comment", async () => {
    await open([comment("p", { pr: 55 })]);
    expect(screen.getByTestId("drawer-open")).toBeDisabled();
    expect(screen.getByText(/not the one this location has now/)).toBeTruthy();
  });

  it("marks a sent comment applied by hand", async () => {
    const mock = await open([comment("s", { status: "sent" }), comment("d")]);
    expect(screen.getAllByTestId("drawer-applied")).toHaveLength(1);
    await press("drawer-applied");
    expect(mock.api.orchestrator.editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", { kind: "mark", id: "s", outcome: "applied", note: "" });
    expect(screen.queryByTestId("drawer-applied")).toBeNull();
    expect(within(screen.getAllByTestId("drawer-comment")[0]!).getByText(/Applied/)).toBeTruthy();
  });

  it("marks a sent comment answered only with a note", async () => {
    const mock = await open([comment("s", { status: "sent" })]);
    await press("drawer-answered");
    expect(screen.getByTestId("drawer-note-save")).toBeDisabled();
    await fireEvent.changeText(screen.getByTestId("drawer-note-input"), "  fixed in 3 places ");
    await press("drawer-note-save");
    expect(mock.api.orchestrator.editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", { kind: "mark", id: "s", outcome: "answered", note: "  fixed in 3 places " });
    expect(screen.queryByTestId("drawer-note")).toBeNull();
    expect(screen.getByText("Reply:   fixed in 3 places ")).toBeTruthy();
  });

  it("discards a source's drafts after a second press, and no other source's", async () => {
    const mock = await open([comment("a"), comment("b", { path: "docs/guide.md" }), comment("p", { pr: 101 })]);
    const [tree] = screen.getAllByTestId("drawer-discard");
    await press(tree!);
    expect(mock.api.orchestrator.editReview).not.toHaveBeenCalled();
    expect(screen.getByTestId("drawer-discard-confirm")).toHaveTextContent(/Discard 2 draft comments\?/);
    await press("drawer-discard-no");
    expect(screen.queryByTestId("drawer-discard-confirm")).toBeNull();
    await press(screen.getAllByTestId("drawer-discard")[0]!);
    await press("drawer-discard-yes");
    expect(mock.api.orchestrator.editReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", { kind: "discard_pending" });
    expect(screen.getAllByTestId("drawer-comment")).toHaveLength(1);
    expect(screen.getByTestId("review-drawer-toggle")).toHaveTextContent("Comments (1)");
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open([comment("s", { status: "sent" })]);
    expect(screen.getByTestId("review-drawer-toggle")).toHaveTextContent("Komentarze (1)");
    expect(screen.getByTestId("drawer-open")).toHaveTextContent("Otwórz");
    expect(screen.getByTestId("drawer-applied")).toHaveTextContent("Oznacz jako zastosowany");
  });

  it("opens a pull request's comment even while the working tree's list has failed (review A F1)", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.listChanges = async () => {
      throw new Error("boom");
    };
    await open([comment("p", { pr: 101, text: "on the pr" })], mock);
    expect(screen.getByTestId("changes-failed")).toBeTruthy();
    await press("drawer-open");
    expect(within(screen.getByTestId("changes-diff")).getByTestId("review-comment")).toHaveTextContent(/on the pr/);
  });

  it("drops a pending open when the user switches source by hand (review A F4)", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.listPrChanges.bind(mock.api.orchestrator);
    let release: (() => void) | undefined;
    mock.api.orchestrator.listPrChanges = (...a) => new Promise((resolve, reject) => (release = () => real(...a).then(resolve, reject)));
    await open([comment("p", { pr: 101 })], mock);
    await press("drawer-open");
    await press("changes-source-worktree");
    await act(async () => {
      release?.();
    });
    await settle();
    // The working tree opens on its own first file, not the pull request's comment file.
    expect(screen.getByTestId("changes-diff").props.accessibilityLabel).toBe("Diff of docs/guide.md");
    expect(screen.queryByTestId("changes-pr-title")).toBeNull();
  });

  it("closes the answer note once the comment is no longer sent (review A F2)", async () => {
    const mock = await open([comment("s", { status: "sent" })]);
    await press("drawer-answered");
    expect(screen.getByTestId("drawer-note")).toBeTruthy();
    await press("drawer-applied");
    expect(screen.queryByTestId("drawer-note")).toBeNull();
    expect(mock.api.orchestrator.editReview).toHaveBeenCalledTimes(1);
  });

  it("keeps the discard question open when the discard is refused (review A F6)", async () => {
    const mock = await open([comment("a")]);
    mock.api.orchestrator.editReview = jest.fn(async () => {
      throw new ApiError("refused", "busy");
    });
    await press("drawer-discard");
    await press("drawer-discard-yes");
    expect(screen.getByTestId("drawer-discard-confirm")).toBeTruthy();
    expect(screen.getByTestId("drawer-error")).toBeTruthy();
  });
});
