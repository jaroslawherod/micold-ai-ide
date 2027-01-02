// #3549: finished workers, merged pull requests and done tasks show a page at a time, and what the feed
// leaves out is read on request.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import type { ChangeInput } from "@micold/protocol/mock";
import { createMockApi } from "@micold/protocol/mock";
import type { ChildRow, PrRow } from "@micold/protocol";
import { Desk } from "../../../src/features/coordination/desk/Desk";
import { loadPage } from "../../support/mockRouter";
import { coordinatorTabKey } from "../../../src/features/coordination/useCoordinatorTab";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1280, height: 900, scale: 1, fontScale: 1 }) }));

const PROJECT = "remote:github.com/acme-org/app";

const child = (coordinator: string, n: number): ChildRow => ({ unit: `u${n}`, coordinator, project: PROJECT, workspace: [], state: "done", last_activity: n, prs: [], ready_to_close: false });
const pr = (coordinator: string, n: number): PrRow => ({ key: `${PROJECT}/app#${n}`, coordinator, project: PROJECT, repository: "app", number: n, state: "merged", ci: "passing", review: "none" });

async function mounted() {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
  window.localStorage.setItem(coordinatorTabKey(id), "children");
  loadPage({ id }, "/coordinator");
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Desk />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const push = async (changes: ChangeInput[]) => {
    await act(async () => {
      for (const change of changes) mock.control.pushChange(change);
    });
  };
  return { mock, id, push };
}

const numbers = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => from + i);

test("finished workers and merged pull requests are not all rendered by default", async () => {
  const { id, push } = await mounted();
  await push(
    numbers(1, 50).flatMap((n): ChangeInput[] => [
      { kind: "upsert", entity: { type: "child", value: child(id, n) } },
      { kind: "upsert", entity: { type: "pr", value: pr(id, n) } },
    ]),
  );

  expect(screen.getByTestId("pr-app-50")).toBeTruthy();
  expect(screen.queryByTestId("pr-app-30")).toBeNull();
  await fireEvent.press(screen.getByTestId("children-finished-toggle"));
  expect(screen.getByTestId("child-line-u50")).toBeTruthy();
  expect(screen.queryByTestId("child-line-u30")).toBeNull();

  await fireEvent.press(screen.getByTestId("children-older"));
  expect(screen.getByTestId("child-line-u30")).toBeTruthy();
  expect(screen.queryByTestId("child-line-u10")).toBeNull();
  await fireEvent.press(screen.getByTestId("prs-older"));
  expect(screen.getByTestId("pr-app-30")).toBeTruthy();
});

test("what the feed leaves out is counted and read on request", async () => {
  const { mock, id, push } = await mounted();
  const coordinator = (await mock.api.orchestrator.getSnapshot()).coordinators!.find((c) => c.id === id)!;
  await push([
    { kind: "upsert", entity: { type: "child", value: child(id, 2) } },
    { kind: "upsert", entity: { type: "coordinator", value: { ...coordinator, older_workers: 1 } } },
  ]);
  const listed = jest.spyOn(mock.api.orchestrator, "listChildren").mockResolvedValue([child(id, 2), child(id, 1)]);

  await fireEvent.press(screen.getByTestId("children-finished-toggle"));
  expect(screen.queryByTestId("child-line-u1")).toBeNull();
  expect(listed).not.toHaveBeenCalled();
  await act(async () => {
    fireEvent.press(screen.getByTestId("children-older"));
  });

  expect(screen.getByTestId("child-line-u1")).toBeTruthy();
  expect(screen.queryByTestId("children-older")).toBeNull();
  // A later change of the feed keeps what was read.
  await push([{ kind: "upsert", entity: { type: "child", value: child(id, 3) } }]);
  expect(screen.getByTestId("child-line-u1")).toBeTruthy();
});
