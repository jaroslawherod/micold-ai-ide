// #3178: the review button of a task, and the Changes view opened for it: feedback to the worker,
// request changes by phase, refusals in words, nothing to send by a viewer.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type Location, type Project, type TaskRow } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { ReviewTaskButton } from "../../../src/features/review/ReviewTaskButton";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { loadPage, routerCalls } from "../../support/mockRouter";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.setTimeout(20_000);

async function settle() {
  await act(async () => {});
  await act(async () => {});
}

async function mounted(body: (at: { project: Project; location: Location }) => React.ReactElement, over: Partial<TaskRow> = {}, mock = createMockApi()) {
  const snapshot = await mock.api.orchestrator.getSnapshot();
  const session = snapshot.sessions[0]!;
  const location = snapshot.locations.find((l) => l.id === session.locationId)!;
  const project = snapshot.projects.find((p) => p.id === location.projectId)!;
  const { view } = renderWithApi(<SnapshotProvider>{body({ project, location })}</SnapshotProvider>, mock);
  await view;
  await settle();
  const task: TaskRow = { id: "a", coordinator: "c", title: "Task a", project: project.id, phase: "review_ship", phase_since: 1_700_000_000, holds_slot: true, position: 0, unit: "u-a", session: session.id, ...over };
  await act(async () => mock.control.pushBatch([{ kind: "upsert", entity: { type: "task", value: task } }]));
  await settle();
  return { mock, location };
}

const view = ({ project, location }: { project: Project; location: Location }) => <ChangesView project={project} location={location} task="a" onClose={jest.fn()} />;
const type = (text: string) => act(async () => void fireEvent.changeText(screen.getByTestId("task-feedback-note"), text));

beforeEach(() => {
  localeStore.getState().setLocale("en");
  loadPage({});
});

describe("the review button of a task (#3178)", () => {
  it("opens the Changes view of the worker's worktree for the task", async () => {
    const { location } = await mounted(() => <ReviewTaskButton unit="u-a" />);
    const button = screen.getByTestId("review-task-a");
    expect(button.props.accessibilityLabel).toBe("Review changes");
    await fireEvent.press(button);
    expect(routerCalls.push).toHaveBeenCalledWith({ pathname: "/sessions", params: { changes: location.id, task: "a" } });
  });

  it.each(["todo", "done"] as const)("is not offered for a %s task", async (phase) => {
    await mounted(() => <ReviewTaskButton task="a" />, { phase });
    expect(screen.queryByTestId("review-task-a")).toBeNull();
  });
});

describe("feedback on a task's changes (#3178)", () => {
  it("sends the note to the task's worker and says so, in place of the session send", async () => {
    const mock = createMockApi();
    const send = jest.spyOn(mock.api.orchestrator, "sendTaskFeedback");
    await mounted(view, {}, mock);
    expect(screen.queryByTestId("review-send")).toBeNull();
    expect(screen.getByTestId("task-feedback-send")).toBeDisabled();
    await type("do it over");
    await fireEvent.press(screen.getByTestId("task-feedback-send"));
    await settle();
    expect(send).toHaveBeenCalledWith("a", { note: "do it over", requestChanges: false, withComments: false });
    expect(screen.getByTestId("task-feedback-sent")).toHaveTextContent("Feedback sent to the worker");
  });

  it("offers request changes in CI, not while implementing, and no approval there", async () => {
    await mounted(view, { phase: "ci" });
    expect(screen.getByTestId("task-feedback-changes")).toBeTruthy();
    expect(screen.queryByTestId("task-feedback-approve")).toBeNull();
  });

  it("only sends while the task is implemented", async () => {
    await mounted(view, { phase: "implement" });
    expect(screen.queryByTestId("task-feedback-changes")).toBeNull();
    expect(screen.queryByTestId("task-feedback-approve")).toBeNull();
  });

  it("keeps the note and says why when the send is refused", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.sendTaskFeedback = async () => {
      throw new ApiError("refused", "no_worker");
    };
    await mounted(view, {}, mock);
    await type("note");
    await fireEvent.press(screen.getByTestId("task-feedback-send"));
    await settle();
    expect(screen.getByTestId("task-feedback-failure")).toHaveTextContent("This task has no worker to send feedback to");
    expect(screen.getByTestId("task-feedback-note").props.value).toBe("note");
  });

  it("gives a viewer nothing to send", async () => {
    const mock = createMockApi();
    mock.control.setRole("viewer");
    await mounted(view, {}, mock);
    expect(screen.queryByTestId("task-feedback")).toBeNull();
  });
});
