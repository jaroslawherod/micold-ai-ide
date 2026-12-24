// #2778 M1 (T001, review B): a coordinator's page in each runtime state the stack cannot reach.
// `starting`, `recovering` and `failed` come only from a dedicated pod (a cluster), so the stack e2e
// sees `not started` and `running`; here the feed drives the rest. The composer is closed with the
// state (and its cause) in words (FR-006), a failed one offers Start again (FR-005, US2 s2), and a
// running one after a recovery says its earlier conversation is not restored (US2 s3).
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import {
  locationId,
  projectId,
  sessionId,
  type CoordinatorView,
} from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { CoordinatorPage } from "../../../src/features/coordination/CoordinatorPage";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import en from "../../../src/i18n/en.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

const PROJECT = "remote:github.com/acme-org/app";

async function mounted() {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [
    PROJECT,
  ]);
  const { view } = renderWithApi(
    <SnapshotProvider>
      <CoordinatorPage id={id} onBack={() => {}} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const runtime = async (r: CoordinatorView["runtime"]) => {
    const view = (await mock.api.orchestrator.listCoordinators()).find(
      (c) => c.id === id,
    )!;
    await act(async () => {
      mock.control.pushChange({
        kind: "upsert",
        entity: { type: "coordinator", value: { ...view, runtime: r } },
      });
    });
  };
  return { mock, id, runtime };
}

const closed = (state: string, cause?: string) =>
  cause
    ? en["coordinator.composer.disabledCause"]
        .replace("{state}", state)
        .replace("{cause}", cause)
    : en["coordinator.composer.disabled"].replace("{state}", state);

describe("CoordinatorPage", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it.each([
    ["starting", en["coordinator.state.starting"]],
    ["recovering", en["coordinator.state.recovering"]],
  ])("closes the composer while %s, saying the state", async (state, words) => {
    const { runtime } = await mounted();
    await runtime({ state, attempts: 1 });
    expect(screen.getByTestId("coordinator-state").props.children).toBe(
      `State: ${words}`,
    );
    expect(
      screen.getByTestId("coordinator-composer-disabled"),
    ).toHaveTextContent(closed(words));
    expect(screen.queryByLabelText("Prompt")).toBeNull();
    expect(screen.queryByText(en["coordinator.action.startAgain"])).toBeNull();
  });

  it("closes the composer when failed, with the cause, and Start again restarts it", async () => {
    const { mock, runtime } = await mounted();
    await runtime({ state: "failed", attempts: 3, cause: "start_failed" });
    expect(
      screen.getByTestId("coordinator-composer-disabled"),
    ).toHaveTextContent(
      closed(
        en["coordinator.state.failed"],
        en["coordinator.cause.startFailed"],
      ),
    );
    const restart = jest.spyOn(mock.api.orchestrator, "startCoordinator");
    await act(async () => {
      fireEvent.press(screen.getByText(en["coordinator.action.startAgain"]));
    });
    expect(restart).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("coordinator-state").props.children).toBe(
      `State: ${en["coordinator.state.running"]}`,
    );
  });

  it("says a recovered session does not restore the earlier conversation", async () => {
    const { runtime } = await mounted();
    const session = "s1";
    await runtime({ state: "running", attempts: 0, session });
    expect(screen.queryByTestId("coordinator-recovered")).toBeNull();
    await runtime({ state: "running", attempts: 1, session });
    expect(screen.getByTestId("coordinator-recovered")).toHaveTextContent(
      en["coordinator.page.recovered"],
    );
  });

  // #2778 D18: the coordinator's own session lives in its state area, a project the snapshot keeps
  // tagged with the coordinator; the page finds the session there and shows its transcript.
  it("shows the transcript of its session in the coordinator's state area", async () => {
    const { mock, id, runtime } = await mounted();
    const snap = await mock.api.orchestrator.getSnapshot();
    const project = {
      ...snap.projects[0]!,
      id: projectId("area"),
      name: "payments area",
      coordinator: id,
    };
    const location = {
      ...snap.locations[0]!,
      id: locationId("area-l"),
      projectId: project.id,
    };
    const session = {
      ...snap.sessions[0]!,
      id: sessionId("area-s"),
      locationId: location.id,
      state: "idle" as const,
    };
    await act(async () => {
      mock.control.pushChange({
        kind: "upsert",
        entity: { type: "project", value: project },
      });
      mock.control.pushChange({
        kind: "upsert",
        entity: { type: "location", value: location },
      });
      mock.control.pushChange({
        kind: "upsert",
        entity: { type: "session", value: session },
      });
    });
    await runtime({ state: "running", attempts: 0, session: session.id });
    expect(screen.queryByTestId("coordinator-composer-disabled")).toBeNull();
    expect(await screen.findByTestId("transcript-view")).toBeTruthy();
  });
});
