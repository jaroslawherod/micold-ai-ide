// #2061 M5f1 T138: the Changes view's send bar over the mock API: it counts the working tree's
// drafts, sends them to the location's session, clears the sent ones, and is off while there is
// nothing to send or a send runs; a refused send is shown in words.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type Location, type Project, type ReviewComment } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.setTimeout(20_000);

type Mock = ReturnType<typeof createMockApi>;
const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature", isDefault: false } as unknown as Location;
const comment = (id: string, over: Partial<ReviewComment> = {}): ReviewComment => ({ id, path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: "t", status: "draft", ...over });

async function settle() {
  await act(async () => {});
  await act(async () => {});
}
async function open(mock: Mock = createMockApi()) {
  const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, mock);
  await view;
  await settle();
  return mock;
}

describe("Sending a review from the Changes view (#2061 M5f1)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("is off with no drafts", async () => {
    await open();
    expect(screen.getByTestId("review-drafts")).toHaveTextContent("No draft comments");
    expect(screen.getByTestId("review-send")).toBeDisabled();
    expect(screen.queryByTestId("review-clear-sent")).toBeNull();
  });

  it("counts the drafts, sends them, then clears the sent comments", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.editReview(project.daemonId, project.id, worktree.id, { kind: "add", path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: "one" });
    await mock.api.orchestrator.editReview(project.daemonId, project.id, worktree.id, { kind: "add", path: "docs/guide.md", side: "new", start: 1, end: 1, quote: ["x"], text: "two" });
    const sendReview = jest.spyOn(mock.api.orchestrator, "sendReview");
    await open(mock);
    expect(screen.getByTestId("review-drafts")).toHaveTextContent("2 draft comments");
    await fireEvent.press(screen.getByTestId("review-send"));
    await settle();
    expect(sendReview).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2");
    expect(screen.getByTestId("review-drafts")).toHaveTextContent("No draft comments");
    await fireEvent.press(screen.getByTestId("review-clear-sent"));
    await settle();
    expect(screen.queryByTestId("review-clear-sent")).toBeNull();
  });

  it("does not count a pull request's drafts", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => ({ comments: [comment("c1", { pr: 7 })], sending: false, marks: [] });
    await open(mock);
    expect(screen.getByTestId("review-drafts")).toHaveTextContent("No draft comments");
  });

  it("is off while the daemon is sending, and says so", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => ({ comments: [comment("c1")], sending: true, marks: [] });
    await open(mock);
    expect(screen.getByTestId("review-sending")).toHaveTextContent("Sending the review to the session…");
    expect(screen.getByTestId("review-send")).toBeDisabled();
  });

  it("shows a refused send in words", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => ({ comments: [comment("c1")], sending: false, marks: [] });
    mock.api.orchestrator.sendReview = async () => {
      throw new ApiError("refused", "busy");
    };
    await open(mock);
    await fireEvent.press(screen.getByTestId("review-send"));
    await settle();
    expect(screen.getByTestId("review-error")).toHaveTextContent("The daemon is busy. Try again in a moment.");
  });

  it("shows a failed read of the comments", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => {
      throw new ApiError("timeout");
    };
    await open(mock);
    expect(screen.getByTestId("review-failed-read")).toHaveTextContent(/Review comments could not be read/);
    expect(screen.queryByTestId("review-send")).toBeNull();
  });

  it("re-reads the comments on Refresh", async () => {
    const mock = await open();
    await act(async () => {
      await mock.api.orchestrator.editReview(project.daemonId, project.id, worktree.id, { kind: "add", path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: "one" });
    });
    await fireEvent.press(screen.getByTestId("changes-refresh"));
    await settle();
    expect(screen.getByTestId("review-drafts")).toHaveTextContent("1 draft comment");
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    expect(screen.getByTestId("review-send")).toHaveTextContent("Wyślij do sesji");
  });
});
