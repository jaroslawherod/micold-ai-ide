// Shared steps of the desk's component tests (#2989): coordinators over the mock, their state by the feed.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import type { CoordinatorView } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { Desk } from "../../../../src/features/coordination/desk/Desk";
import { loadPage } from "../../../support/mockRouter";
import { renderWithApi } from "../../../support/renderWithApi";

export const PROJECT = "remote:github.com/acme-org/app";

export type Mock = ReturnType<typeof createMockApi>;

/** A mock with coordinators of these names; the answer has their ids by name. */
export async function withCoordinators(...names: string[]): Promise<{ mock: Mock; ids: Record<string, string> }> {
  const mock = createMockApi();
  const ids: Record<string, string> = {};
  for (const name of names) ids[name] = (await mock.api.orchestrator.createCoordinator(name, [PROJECT])).id;
  return { mock, ids };
}

/** Renders the desk at the address with `params`. */
export async function openDesk(mock: Mock, params: Record<string, string>): Promise<void> {
  loadPage(params, "/coordinator");
  await renderWithApi(
    <SnapshotProvider>
      <Desk />
    </SnapshotProvider>,
    mock,
  ).view;
  await act(async () => {});
}

export async function setRuntime(mock: Mock, id: string, runtime: CoordinatorView["runtime"], over: Partial<CoordinatorView> = {}): Promise<void> {
  const view = (await mock.api.orchestrator.listCoordinators()).find((c) => c.id === id)!;
  await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "coordinator", value: { ...view, ...over, runtime } } }));
}

/** Runs coordinator `id` on the fixture's session number `at`; answers the session's id. */
export async function run(mock: Mock, id: string, at = 0, attempts = 0): Promise<string> {
  const session = (await mock.api.orchestrator.getSnapshot()).sessions[at]!.id;
  await setRuntime(mock, id, { state: "running", attempts, session });
  return session;
}

export const press = (testID: string) => act(async () => void fireEvent.press(screen.getByTestId(testID)));
