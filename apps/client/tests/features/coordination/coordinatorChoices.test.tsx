// #2811: change a coordinator's and its workers' model and effort, and see them.
import React from "react";
import { act, fireEvent, screen, waitFor } from "@testing-library/react-native";
import type { Session } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { shownChoice } from "../../../src/features/coordination/child";
import { CoordinatorPage } from "../../../src/features/coordination/CoordinatorPage";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { loadPage } from "../../support/mockRouter";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

const PROJECT = "remote:github.com/acme-org/app";

beforeEach(() => {
  localeStore.getState().setLocale("en");
  loadPage();
});

const press = async (testID: string) => {
  await act(async () => {
    fireEvent.press(screen.getByTestId(testID));
  });
};

describe("shownChoice", () => {
  const session = (over: Partial<Session>) => ({ kind: "structured", ...over }) as Session;

  it("takes the reported model, then the session's choice", () => {
    expect(shownChoice(session({ model: "opus", reported_model: "claude-opus-x", effort: "high" }))).toEqual({ model: "claude-opus-x", effort: "high" });
    expect(shownChoice(session({ model: "opus" }))).toEqual({ model: "opus", effort: "default" });
  });

  it("shows what is stored only while there is no session, and Default for a terminal", () => {
    const stored = { model: "sonnet", effort: "low" };
    expect(shownChoice(undefined, stored)).toEqual(stored);
    expect(shownChoice(session({}), stored)).toEqual({ model: "default", effort: "default" });
    expect(shownChoice(session({ kind: "terminal", model: "opus" }))).toEqual({ model: "default", effort: "default" });
  });
});

describe("a coordinator's choices on its page", () => {
  it("shows them, and a change of the workers' default is sent alone and shown", async () => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT], { model: "opus", effort: "high" });
    const { view } = renderWithApi(
      <SnapshotProvider>
        <CoordinatorPage id={id} onBack={() => {}} />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("coordinator-choices")).toHaveTextContent("Coordinator: model Opus, effort High");
    expect(screen.getByTestId("coordinator-worker-choices-shown")).toHaveTextContent("New workers: model Default, effort Default");

    const projects = jest.spyOn(mock.api.orchestrator, "setCoordinatorProjects");
    const choices = jest.spyOn(mock.api.orchestrator, "setCoordinatorChoices");
    await act(async () => {
      fireEvent.press(screen.getByText("Edit projects and models"));
    });
    await waitFor(() => expect(screen.getByRole("checkbox", { checked: true })).toBeTruthy());
    await press("coordinator-worker-choices-model");
    await press("coordinator-worker-choices-model-sonnet");
    await act(async () => {
      fireEvent.press(screen.getByText("Save"));
    });
    expect(choices).toHaveBeenCalledWith(id, { model: "opus", effort: "high", worker_model: "sonnet" });
    expect(projects).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.getByTestId("coordinator-worker-choices-shown")).toHaveTextContent("New workers: model Sonnet, effort Default"));
  });
});
