// #3061 US3: a project's combined flow in its settings, what stands in its place when there is none, and asking
// again.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import type { ProjectFlow, ProjectFlowStep } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { ProjectFlowGroup } from "../../../src/features/workspaces/ProjectFlowGroup";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { PROJECT } from "../../support/workerTuning";

beforeEach(() => localeStore.getState().setLocale("en"));

const COMMIT = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
const NEXT = "9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c";
const id = (part: string) => `project-flow-${PROJECT}-${part}`;
const step = (stepId: string, name: string, more: Partial<ProjectFlowStep> = {}): ProjectFlowStep => ({ id: stepId, name, kind: "command", layer: "project", part: "default", paths: [], labels: [], ...more });
const combined = (more: Partial<Extract<ProjectFlow, { kind: "combined" }>> = {}): ProjectFlow => ({
  kind: "combined",
  commit: COMMIT,
  repository: "app",
  has_files: true,
  worker_prompt: "none",
  actions: [
    { action: "check", column: "implement", steps: [step("check/1", "test", { paths: ["src/**"], labels: ["Docs"], flow: ["default"] }), step("check/2", "later", { kind: "another", layer: "framework" })] },
    { action: "review", column: "implement", skipped: "Reviews happen on GitHub.", steps: [] },
    { action: "prepare", column: "todo", steps: [] },
    { action: "odd", column: "elsewhere", steps: [] },
  ],
  warnings: ["a step folder that nothing uses"],
  ...more,
});

const press = (testID: string) => act(async () => void fireEvent.press(screen.getByTestId(testID)));

/** The group of `PROJECT`, as its card in the settings shows it. */
async function render(mock: ReturnType<typeof createMockApi>) {
  const project = (await mock.api.orchestrator.listProjectRegistry()).find((p) => p.identity === PROJECT)!;
  const group = (
    <SnapshotProvider>
      <ProjectFlowGroup project={project} />
    </SnapshotProvider>
  );
  await renderWithApi(group, mock).view;
  await act(async () => {});
}

async function open(flow?: ProjectFlow) {
  const mock = createMockApi();
  if (flow) mock.control.setProjectFlow(PROJECT, flow);
  await render(mock);
  return mock;
}

it("lists each action with its column, each step with its kind, layer and conditions, and each skip", async () => {
  await open(combined());
  for (const text of [
    "check · Implement",
    "1. test",
    "command · project · when paths src/** · when labels Docs · when the flow is default",
    "2. later",
    "another · framework",
    "review · Implement",
    "skipped",
    "Reviews happen on GitHub.",
    "prepare · To do",
    "This action has no steps.",
    "odd · elsewhere",
    "a step folder that nothing uses",
  ])
    expect(screen.getAllByText(text).length).toBeGreaterThan(0);
  expect(screen.queryByText("This project has no flow files: Micold's light flow is in force.")).toBeNull();
});

it("says that there are no flow files, and what a worker.md does, and reads again for the newest commit", async () => {
  const mock = await open(combined({ has_files: false }));
  expect(screen.getByText("This project has no flow files: Micold's light flow is in force.")).toBeTruthy();

  mock.control.setProjectFlow(PROJECT, combined({ commit: NEXT, worker_prompt: "addition" }));
  await press(id("again"));
  expect(screen.getByText(".micold/prompts/worker.md adds to the worker's instructions.")).toBeTruthy();
  expect(screen.getByText(/9f8e7d6/)).toBeTruthy();

  mock.control.setProjectFlow(PROJECT, combined({ worker_prompt: "replacement" }));
  await press(id("again"));
  expect(screen.getByText(/replaces the worker's instructions/)).toBeTruthy();
  // Only what still has a step or a skip is left.
  expect(screen.queryByTestId("project-flow-action-prepare")).toBeNull();
  expect(screen.getByTestId("project-flow-action-review")).toBeTruthy();
});

it("shows every mistake, or why the files could not be read, in place of a flow", async () => {
  const mock = await open({ kind: "mistakes", commit: COMMIT, mistakes: [{ file: ".micold/flow/flow.toml", line: 4, reason: "wrong" }, { file: "worker.md", reason: "not closed" }], more: 2 });
  expect(screen.getByText("The flow files have mistakes, so no task can start. Read at commit 1a2b3c4.")).toBeTruthy();
  expect(screen.getByTestId(`${id("mistake")}-0`)).toBeTruthy();
  expect(screen.getByText(/and 2 more mistakes/)).toBeTruthy();
  expect(screen.queryByTestId("project-flow-action-check")).toBeNull();

  mock.control.setProjectFlow(PROJECT, { kind: "unreadable", reason: "refused", detail: "GitHub answered 401" });
  await press(id("again"));
  expect(screen.getByText(/GitHub refused to answer/)).toBeTruthy();
  expect(screen.getByText("GitHub answered 401")).toBeTruthy();
});

it("says that the request failed and offers to repeat it, once", async () => {
  const mock = createMockApi();
  mock.control.setProjectFlow(PROJECT, () => Promise.reject(new Error("no")));
  await render(mock);
  expect(screen.getByTestId(id("failed"))).toBeTruthy();
  expect(screen.queryByTestId(id("again"))).toBeNull();
  mock.control.setProjectFlow(PROJECT, combined());
  await act(async () => void fireEvent.press(screen.getByRole("button", { name: "Retry loading Flow" })));
  expect(screen.getByTestId("project-flow-step-check/1")).toBeTruthy();
});
