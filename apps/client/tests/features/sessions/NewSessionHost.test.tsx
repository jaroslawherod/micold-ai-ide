// 2310 FR-009 (research R6): the host of the New session dialog opens the new-worktree flow from the
// Picker's "+ New worktree…" and returns to the session dialog on Details for the worktree it made.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { locationId, type SessionId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { NewSessionHost } from "../../../src/features/sessions/NewSessionHost";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

async function show() {
  const dismissed = jest.fn();
  const created: SessionId[] = [];
  const mock = createMockApi();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <NewSessionHost preferredLocationId={locationId("d1-p2-l3")} onDismiss={dismissed} onCreated={(id) => created.push(id)} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { dismissed, created, mock };
}
const toWorktreeDialog = async () => {
  await act(async () => fireEvent.press(screen.getByTestId("new-session-new-worktree")));
  expect(screen.queryByTestId("new-session-dialog")).toBeNull();
};

describe("NewSessionHost", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("opens on the Picker", async () => {
    await show();
    expect(screen.getByTestId("new-session-picker")).toBeTruthy();
  });

  it("opens the new-worktree dialog of the selected project from the link, and closes with it", async () => {
    const { dismissed } = await show();
    await toWorktreeDialog();
    expect(screen.getByTestId("new-worktree-dialog")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("new-worktree-cancel")));
    expect(dismissed).toHaveBeenCalledTimes(1);
  });

  it("goes on to Details of the new worktree, with the first prompt's source, once it is created", async () => {
    const { mock } = await show();
    const calls: unknown[][] = [];
    const real = mock.api.orchestrator.renderPromptTemplate;
    mock.api.orchestrator.renderPromptTemplate = async (...args) => {
      calls.push(args);
      return (await real(...args)) ?? "";
    };
    await toWorktreeDialog();
    await act(async () => fireEvent.changeText(screen.getByTestId("worktree-branch-name"), "from-host"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Create" })));
    expect(screen.getByTestId("new-session-start")).toBeTruthy();
    expect(screen.queryByTestId("new-session-next")).toBeNull();
    expect(screen.getByText("project-12 / from-host")).toBeTruthy();
    expect(calls[0]?.[0]).toBe("d1");
    expect(calls[0]?.[1]).toBe("d1-p2");
  });
});
