// #2778 M4 (T047, T051): the coordinator page's children and inbox from the mock's feed.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import type { ChildRow, QuestionRow } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { CoordinatorPage } from "../../../src/features/coordination/CoordinatorPage";
import { coordinatorTabKey } from "../../../src/features/coordination/useCoordinatorTab";
import { CoordinatorsSection } from "../../../src/features/coordination/CoordinatorsSection";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import en from "../../../src/i18n/en.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

const PROJECT = "remote:github.com/acme-org/app";

async function mounted(withSidebar = false, tab: "chat" | "children" | "inbox" = "children") {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [
    PROJECT,
  ]);
  window.localStorage.setItem(coordinatorTabKey(id), tab);
  const { view } = renderWithApi(
    <SnapshotProvider>
      {withSidebar ? <CoordinatorsSection /> : null}
      <CoordinatorPage id={id} onBack={() => {}} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const child = (unit: string, over: Partial<ChildRow> = {}): ChildRow => ({
    unit,
    coordinator: id,
    project: PROJECT,
    workspace: ["api", "web"],
    state: "working",
    last_activity: 1,
    prs: [],
    ready_to_close: false,
    ...over,
  });
  const question = (
    request_id: string,
    over: Partial<QuestionRow> = {},
  ): QuestionRow => ({
    request_id,
    coordinator: id,
    asker_session: "w1",
    asker_unit: "u1",
    subject: "Which base?",
    body: "",
    options: [],
    created_at: 1,
    escalated: true,
    status: "pending",
    ...over,
  });
  const push = async (
    ...entities: (
      | { type: "child"; value: ChildRow }
      | { type: "question"; value: QuestionRow }
    )[]
  ) => {
    await act(async () => {
      mock.control.pushBatch(
        entities.map((entity) => ({ kind: "upsert" as const, entity })),
      );
    });
  };
  return { mock, id, child, question, push };
}

describe("children and Needs you (#2778 M4)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the empty state, then rows with project chip, repository count, state and PRs", async () => {
    const { child, push } = await mounted();
    expect(screen.getByTestId("children-empty")).toBeTruthy();
    await push({
      type: "child",
      value: child("u1", {
        state: "ready_for_review",
        prs: [
          { repository: "api", number: 12 },
          { repository: "web", number: 3 },
        ],
      }),
    });
    expect(screen.getByTestId("child-state-u1")).toHaveTextContent(
      en["child.state.readyForReview"],
    );
    expect(screen.getByTestId("child-project-u1")).toHaveTextContent(
      /2 repositories/,
    );
    expect(
      screen.getAllByTestId("child-pr-u1").map((n) => n.props.children ?? ""),
    ).toHaveLength(2);
    expect(screen.getByText(/\/api #12/)).toBeTruthy();
  });

  it("collapses finished children", async () => {
    const { child, push } = await mounted();
    await push({ type: "child", value: child("u1", { state: "done" }) });
    expect(screen.queryByTestId("child-state-u1")).toBeNull();
    await act(async () =>
      fireEvent.press(screen.getByTestId("children-finished-toggle")),
    );
    expect(screen.getByTestId("child-state-u1")).toHaveTextContent(
      en["child.state.done"],
    );
  });

  it("answers by option; the question shows answered and the badge clears", async () => {
    const { question, push } = await mounted(true, "inbox");
    await push({
      type: "question",
      value: question("q1", { options: ["main", "next"] }),
    });
    expect(screen.getByTestId("coordinator-row-badge-payments")).toBeTruthy();
    expect(screen.getByTestId("question-from-q1")).toHaveTextContent(/q1/);
    await act(async () => {
      fireEvent.press(screen.getByLabelText("Answer main"));
    });
    expect(screen.getByTestId("question-answered-q1")).toHaveTextContent(
      /main/,
    );
    expect(screen.queryByTestId("coordinator-row-badge-payments")).toBeNull();
  });

  it("refuses an answer after the coordinator answered first, naming it", async () => {
    const { question, push } = await mounted(false, "inbox");
    await push({ type: "question", value: question("q1") });
    await act(async () =>
      fireEvent.changeText(screen.getByTestId("question-text-q1"), "main"),
    );
    await push({
      type: "question",
      value: question("q1", {
        status: "answered",
        answered_by: { kind: "coordinator" },
        answer: "next",
      }),
    });
    expect(screen.getByTestId("question-answered-q1")).toHaveTextContent(
      en["question.answeredBy.coordinator"].replace("{answer}", "next"),
    );
    expect(screen.queryByTestId("question-send-q1")).toBeNull();
  });

  // BUG-2936: the bounce limit's question, which no agent answers.
  const LIMIT = { subject: "Go on after 3 failed runs?", body: "build failed", options: ["Go on"], user_only: true };

  it.each(["chat", "inbox"] as const)("a question for the user alone takes its option and free text on %s", async (tab) => {
    const { mock, question, push } = await mounted(false, tab);
    const sent = jest.spyOn(mock.api.orchestrator, "answerQuestion");
    await push({ type: "question", value: question("q1", LIMIT) });
    expect(screen.getByTestId("question-q1")).toHaveTextContent(/Go on after 3 failed runs\?build failed/);
    await act(async () => void fireEvent.changeText(screen.getByTestId("question-text-q1"), "raise the timeout"));
    await act(async () => void fireEvent.press(screen.getByTestId("question-send-q1")));
    expect(sent).toHaveBeenLastCalledWith("q1", { text: "raise the timeout" });
    await push({ type: "question", value: question("q2", LIMIT) });
    await act(async () => void fireEvent.press(screen.getByRole("button", { name: "Answer Go on" })));
    expect(sent).toHaveBeenLastCalledWith("q2", { option: "Go on" });
    expect(screen.queryAllByTestId("question-q2")).toHaveLength(tab === "chat" ? 0 : 1);
    expect(screen.queryByTestId("question-send-q2")).toBeNull();
  });

  it("the chat shows no other question, and an ordinary one with options takes no free text", async () => {
    const { question, push } = await mounted(false, "chat");
    await push({ type: "question", value: question("q1", { options: ["main", "next"] }) });
    expect(screen.queryByTestId("chat-questions")).toBeNull();
    await act(async () => void fireEvent.press(screen.getByTestId("coordinator-tab-inbox")));
    expect(screen.getByTestId("question-q1")).toBeTruthy();
    expect(screen.queryByTestId("question-text-q1")).toBeNull();
  });

  it("a viewer reads the question on the chat and cannot answer it", async () => {
    const { mock, question, push } = await mounted(false, "chat");
    await act(async () => mock.control.setRole("viewer"));
    await push({ type: "question", value: question("q1", LIMIT) });
    expect(screen.getByTestId("question-q1")).toBeTruthy();
    expect(screen.queryByTestId("question-text-q1")).toBeNull();
    expect(screen.queryByRole("button", { name: "Answer Go on" })).toBeNull();
  });

  it("an asker-gone question can be dismissed and leaves", async () => {
    const { question, push } = await mounted(false, "inbox");
    await push({
      type: "question",
      value: question("q1", { status: "asker_gone" }),
    });
    expect(screen.getByTestId("question-asker-gone-q1")).toBeTruthy();
    await act(async () => {
      fireEvent.press(screen.getByTestId("question-dismiss-q1"));
    });
    expect(screen.queryByTestId("question-q1")).toBeNull();
  });

  it("opens a child's transcript with a way back", async () => {
    const { child, push } = await mounted();
    await push({ type: "child", value: child("u1") });
    await act(async () =>
      fireEvent.press(screen.getByLabelText(/Open .*working/)),
    );
    expect(screen.getByTestId("child-transcript")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("child-back")));
    expect(screen.queryByTestId("child-transcript")).toBeNull();
  });
});
