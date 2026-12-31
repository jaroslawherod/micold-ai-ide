// #2992 US4 (FR-013), data-model.md *What is shown*: the desk's header and the coordinator dialog name the Settings
// default behind "Default", and a running session shows what it runs on, never a later default.
import React from "react";
import { act, screen, waitFor } from "@testing-library/react-native";
import { sessionId, type Snapshot } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { NewCoordinatorDialog } from "../../../src/features/coordination/NewCoordinatorDialog";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { loadPage } from "../../support/mockRouter";
import { renderWithApi } from "../../support/renderWithApi";
import { openDesk, press, PROJECT, type Mock } from "./desk/support";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  loadPage();
});

/** The settings view of coordinator `id`, which names the workers', with the bar's details panel open for its own. */
const view = async (mock: Mock, id: string) => {
  await openDesk(mock, { id, view: "settings" });
  await press("bar-details");
};
const own = () => screen.getByTestId("coordinator-choices");
/** The new workers' model and effort, as the settings view's chips name them. */
const workers = (model: string, effort: string) => {
  expect(screen.getByTestId("coordinator-settings-worker-model")).toHaveAccessibleName(`Model: ${model}`);
  expect(screen.getByTestId("coordinator-settings-worker-effort")).toHaveAccessibleName(`Effort: ${effort}`);
};
const defaults = (mock: Mock, coordinator: string | null, worker: string | null) =>
  act(async () => mock.control.pushChange({ kind: "default-models", defaultModels: { coordinator, worker } }));
/** The coordinator's row with `runtime`, as the feed brings it. */
const runtime = async (mock: Mock, id: string, over: object) => {
  const row = (await mock.api.orchestrator.listCoordinators()).find((c) => c.id === id)!;
  await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "coordinator", value: { ...row, runtime: { ...row.runtime, ...over } } } }));
};

describe("the models the desk's details panel names", () => {
  it("are the Settings defaults behind Default while no session runs, and follow a change", async () => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
    await view(mock, id);
    expect(own()).toHaveTextContent("Coordinator: model Default, effort Default");
    workers("Default", "Default");
    await defaults(mock, "opus", "haiku");
    expect(own()).toHaveTextContent("Coordinator: model Default (Opus), effort Default");
    workers("Default (Haiku)", "Default");
  });

  it("are the coordinator's own choices where it has them", async () => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT], { model: "sonnet", effort: "high", worker_model: "opus" });
    await view(mock, id);
    await defaults(mock, "haiku", "haiku");
    expect(own()).toHaveTextContent("Coordinator: model Sonnet, effort High");
    workers("Opus", "Default");
  });

  it("are what a running session runs on, and the default again once it ended", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.setDefaultModel("coordinator", "opus");
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
    await mock.api.orchestrator.startCoordinatorSession(id);
    await view(mock, id);
    await defaults(mock, "haiku", null);
    expect(own()).toHaveTextContent("Coordinator: model Opus, effort Default");
    const snap = await mock.api.orchestrator.getSnapshot();
    const session = snap.sessions.find((s) => s.id === snap.coordinators!.find((c) => c.id === id)!.runtime.session)!;
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...session, reportedModel: "claude-sonnet-4-5" } } }));
    expect(own()).toHaveTextContent("Coordinator: model Sonnet 4.5, effort Default");
    await runtime(mock, id, { state: "failed" });
    expect(own()).toHaveTextContent("Coordinator: model Default (Haiku), effort Default");
  });

  it("are what the next start uses once the session is stopped, though the runtime still says running", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.setDefaultModel("coordinator", "opus");
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
    await mock.api.orchestrator.startCoordinatorSession(id);
    await view(mock, id);
    await defaults(mock, "haiku", null);
    expect(own()).toHaveTextContent("Coordinator: model Opus, effort Default");
    const snap = await mock.api.orchestrator.getSnapshot();
    const session = snap.sessions.find((s) => s.id === snap.coordinators!.find((c) => c.id === id)!.runtime.session)!;
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...session, state: "stopped" } } }));
    expect(own()).toHaveTextContent("Coordinator: model Default (Haiku), effort Default");
  });

  it("are plain Default for a session that runs on the AI CLI's own, or is not listed yet", async () => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
    await mock.api.orchestrator.startCoordinatorSession(id);
    await view(mock, id);
    await defaults(mock, "opus", "opus");
    expect(own()).toHaveTextContent("Coordinator: model Default, effort Default");
    await runtime(mock, id, { session: sessionId("later") });
    expect(own()).toHaveTextContent("Coordinator: model Default, effort Default");
  });

  it("are plain Default while the pair was not read", async () => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
    const read = mock.api.orchestrator.getSnapshot;
    jest.spyOn(mock.api.orchestrator, "getSnapshot").mockImplementation(async () => ({ ...(await read()), defaultModels: undefined }) as Snapshot);
    await view(mock, id);
    expect(own()).toHaveTextContent("Coordinator: model Default, effort Default");
  });
});

describe("the models the coordinator dialog names", () => {
  const chip = (testID: string) => screen.getByTestId(testID).props.accessibilityLabel as string;

  it("are the matching Settings default on each chip and its Default item", async () => {
    const mock = createMockApi();
    await renderWithApi(
      <SnapshotProvider>
        <NewCoordinatorDialog onDismiss={() => {}} onDone={() => {}} />
      </SnapshotProvider>,
      mock,
    ).view;
    await waitFor(() => expect(screen.getByTestId("new-coordinator-projects")).toBeTruthy());
    expect(chip("coordinator-own-choices-model")).toBe("Model: Default");
    await defaults(mock, "opus", "haiku");
    expect(chip("coordinator-own-choices-model")).toBe("Model: Default (Opus)");
    expect(chip("coordinator-worker-choices-model")).toBe("Model: Default (Haiku)");
    expect(chip("coordinator-worker-choices-effort")).toBe("Effort: Default");
    await press("coordinator-worker-choices-model");
    expect(screen.getByTestId("coordinator-worker-choices-model-default")).toHaveTextContent("Default (Haiku)");
    await press("coordinator-worker-choices-model-sonnet");
    expect(chip("coordinator-worker-choices-model")).toBe("Model: Sonnet");
  });
});
