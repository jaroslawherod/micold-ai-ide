// #2778 M1 (T001, T002 at component level): the sidebar section, the New and Edit dialogs, the page's
// Start and Remove, its route, and a project's repositories, over the mock API and its feed. The stack
// e2e runs the same journeys on three engines; these keep each control's handler under test.
import React from "react";
import { act, fireEvent, screen, waitFor } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import Coordinator from "../../../app/(app)/coordinator";
import { CoordinatorPage } from "../../../src/features/coordination/CoordinatorPage";
import { CoordinatorsSection } from "../../../src/features/coordination/CoordinatorsSection";
import { ProjectRepositories } from "../../../src/features/workspaces/ProjectRepositories";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { loadPage, routerCalls } from "../../support/mockRouter";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

const PROJECT = "remote:github.com/acme-org/app";

async function mount(ui: React.ReactElement, mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>{ui}</SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

const press = async (label: string | RegExp) => {
  await act(async () => {
    fireEvent.press(screen.getByText(label));
  });
};

beforeEach(() => {
  localeStore.getState().setLocale("en");
  loadPage();
});

describe("CoordinatorsSection and the New dialog", () => {
  it("refuses an empty name and no project, before creating", async () => {
    await mount(<CoordinatorsSection />);
    expect(screen.getByText("No coordinators yet.")).toBeTruthy();
    await press("New coordinator");
    await waitFor(() => expect(screen.getByRole("checkbox")).toBeTruthy());
    expect(
      screen.getByRole("checkbox").props.accessibilityLabel ??
        screen.getByText(/\(1 repository\)/),
    ).toBeTruthy();
    await press("Create");
    expect(screen.getByTestId("new-coordinator-failure")).toHaveTextContent(
      "Give the coordinator a name.",
    );
    await act(async () =>
      fireEvent.changeText(screen.getByLabelText("Name"), "payments"),
    );
    await press("Create");
    expect(screen.getByTestId("new-coordinator-failure")).toHaveTextContent(
      "Tick at least one project.",
    );
    await act(async () => {
      fireEvent.press(screen.getByRole("checkbox"));
    });
    // The created row's page opens through the router, loaded on use (not under jest); creating is
    // covered by the page's edit and by the stack e2e.
  });

  it("shows a refusal from the server in words and keeps the dialog", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
    await mount(<CoordinatorsSection />, mock);
    await press("New coordinator");
    await waitFor(() => expect(screen.getByRole("checkbox")).toBeTruthy());
    await act(async () =>
      fireEvent.changeText(screen.getByLabelText("Name"), "payments"),
    );
    await act(async () => {
      fireEvent.press(screen.getByRole("checkbox"));
    });
    await press("Create");
    await waitFor(() =>
      expect(screen.getByTestId("new-coordinator-failure")).toHaveTextContent(
        "A coordinator with that name already exists.",
      ),
    );
    await press("Cancel");
    expect(screen.queryByTestId("new-coordinator-dialog")).toBeNull();
  });
});

describe("CoordinatorPage actions", () => {
  it("starts, edits the selection and removes", async () => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [
      PROJECT,
    ]);
    const removed = jest.fn();
    await mount(<CoordinatorPage id={id} onBack={removed} />, mock);
    expect(
      screen.getByTestId("coordinator-composer-disabled"),
    ).toHaveTextContent(
      "The chat is closed while the coordinator is not started.",
    );
    const start = jest.spyOn(mock.api.orchestrator, "startCoordinatorSession");
    await press("Start");
    expect(start).toHaveBeenCalledWith(id);
    await waitFor(() =>
      expect(screen.getByTestId("coordinator-state").props.children).toBe(
        "State: running",
      ),
    );

    const edit = jest.spyOn(mock.api.orchestrator, "setCoordinatorProjects");
    await press("Edit projects and models");
    await waitFor(() =>
      expect(screen.getByRole("checkbox", { checked: true })).toBeTruthy(),
    );
    await act(async () => {
      fireEvent.press(screen.getByRole("checkbox"));
    });
    await press("Save");
    expect(screen.getByTestId("new-coordinator-failure")).toHaveTextContent(
      "Tick at least one project.",
    );
    await act(async () => {
      fireEvent.press(screen.getByRole("checkbox"));
    });
    await press("Save");
    expect(edit).toHaveBeenCalledWith(id, [PROJECT]);
    await waitFor(() =>
      expect(screen.queryByTestId("new-coordinator-dialog")).toBeNull(),
    );

    await press("Remove");
    await press("Remove coordinator");
    await waitFor(() =>
      expect(
        screen.getByText("This coordinator no longer exists."),
      ).toBeTruthy(),
    );
  });

  it("says a removed coordinator no longer exists", async () => {
    await mount(<CoordinatorPage id="gone" onBack={() => {}} />);
    expect(screen.getByText("This coordinator no longer exists.")).toBeTruthy();
  });
});

describe("the coordinator route", () => {
  it("reads its id and goes back, or home with nothing to go back to", async () => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("payments", [
      PROJECT,
    ]);
    loadPage({ id }, "/coordinator");
    const { view } = renderWithApi(<Coordinator />, mock);
    await view;
    await act(async () => {});
    expect(await screen.findByText("payments")).toBeTruthy();
    await act(async () => {
      fireEvent.press(screen.getAllByText("Back")[0]!);
    });
    expect(routerCalls.replace).toHaveBeenCalledWith("/");
  });
});

describe("ProjectRepositories", () => {
  it("adds, makes the harness, refuses the harness, removes, and lists no warnings", async () => {
    const mock = createMockApi();
    const [entry] = (await mock.api.orchestrator.listProjectRegistry()).filter(
      (p) => p.identity === PROJECT,
    );
    const applied = jest.fn();
    await mount(
      <ProjectRepositories project={entry!} beginSave={() => applied} />,
      mock,
    );
    expect(screen.getByText("No warnings.")).toBeTruthy();
    await act(async () =>
      fireEvent.changeText(
        screen.getByLabelText("Repository URL for app"),
        "https://github.com/acme/second",
      ),
    );
    await press("Add repository");
    await waitFor(() =>
      expect(screen.getByTestId("project-repository-second")).toBeTruthy(),
    );
    expect(applied).toHaveBeenCalledTimes(1);

    await press("Make second the harness");
    await waitFor(() =>
      expect(
        screen.getByTestId("project-repository-harness-second"),
      ).toBeTruthy(),
    );

    await press("Remove repository second");
    await press(/^Remove repository$/);
    await waitFor(() =>
      expect(screen.getByTestId("repository-remove-dialog")).toHaveTextContent(
        /This repository is the harness/,
      ),
    );
    await press("Cancel");
    await press("Make app the harness");
    await waitFor(() =>
      expect(screen.getByTestId("project-repository-harness-app")).toBeTruthy(),
    );
    await press("Remove repository second");
    await press(/^Remove repository$/);
    await waitFor(() =>
      expect(screen.queryByTestId("project-repository-second")).toBeNull(),
    );
  });
});
