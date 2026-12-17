// #2284: an agent's destructive MCP tool waits for the user; the web client shows it and answers it.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ConfirmationHost } from "../../src/features/session/ConfirmationHost";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

const stop = { daemon: daemonId("d1"), operation: "stop_session" as const, target: "fix login", requester: "main" };

async function open() {
  const mock = createMockApi();
  const { view } = renderWithApi(<ConfirmationHost />, mock);
  await view;
  return mock;
}

describe("ConfirmationHost", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows nothing while no agent waits", async () => {
    await open();
    expect(screen.queryByTestId("confirmation-dialog")).toBeNull();
  });

  it("names the tool, the target and the requester, and confirms", async () => {
    const mock = await open();
    await act(async () => void mock.control.requestConfirmation(stop));
    expect(screen.getByText("main wants to stop the session “fix login”.")).toBeTruthy();
    expect(screen.getByText("Tool: stop_session")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Confirm" })));
    expect(mock.control.confirmationAnswers()).toEqual([{ id: 1, allow: true }]);
    expect(screen.queryByTestId("confirmation-dialog")).toBeNull();
  });

  it("denies, and shows what a worktree delete would lose", async () => {
    const mock = await open();
    await act(async () => void mock.control.requestConfirmation({ ...stop, operation: "delete_worktree", target: "fix/1", unsavedFiles: 2, unpushedCommits: 1 }));
    expect(screen.getByText("Unsaved files: 2. Unpushed commits: 1.")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Deny" })));
    expect(mock.control.confirmationAnswers()).toEqual([{ id: 1, allow: false }]);
  });

  it("asks no viewer (#1736 FR-004)", async () => {
    const mock = createMockApi();
    mock.control.setRole("viewer");
    await renderWithApi(<ConfirmationHost />, mock).view;
    await act(async () => void mock.control.requestConfirmation(stop));
    expect(screen.queryByTestId("confirmation-dialog")).toBeNull();
  });

  it("shows the next request once the first is answered", async () => {
    const mock = await open();
    await act(async () => {
      mock.control.requestConfirmation(stop);
      mock.control.requestConfirmation({ ...stop, operation: "delete_session", target: "old" });
    });
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Deny" })));
    expect(screen.getByText("main wants to delete the session “old”.")).toBeTruthy();
  });

  it("says a retained prompt is no longer waited on and counts down its time left", async () => {
    jest.useFakeTimers();
    try {
      const mock = await open();
      await act(async () => void mock.control.requestConfirmation({ ...stop, retained: true, expiresInMs: 599_000 }));
      expect(screen.getByText("The agent is no longer waiting. It will apply your answer when it asks again.")).toBeTruthy();
      expect(screen.getByText("Expires in 9:59.")).toBeTruthy();
      await act(async () => void jest.advanceTimersByTime(1000));
      expect(screen.getByText("Expires in 9:58.")).toBeTruthy();
      // A background tab skips ticks: the next one is still right.
      await act(async () => void jest.setSystemTime(Date.now() + 120_000));
      await act(async () => void jest.advanceTimersByTime(1000));
      expect(screen.getByText("Expires in 7:57.")).toBeTruthy();
      expect(screen.getByRole("button", { name: "Confirm" })).toBeTruthy();
      expect(screen.getByRole("button", { name: "Deny" })).toBeTruthy();
      await act(async () => fireEvent.press(screen.getByRole("button", { name: "Confirm" })));
      expect(mock.control.confirmationAnswers()).toEqual([{ id: 1, allow: true }]);
      expect(screen.queryByTestId("confirmation-dialog")).toBeNull();
    } finally {
      jest.useRealTimers();
    }
  });

  it("shows neither retained line for a prompt the agent still waits on", async () => {
    const mock = await open();
    await act(async () => void mock.control.requestConfirmation(stop));
    expect(screen.queryByText(/no longer waiting/)).toBeNull();
    expect(screen.queryByText(/Expires in/)).toBeNull();
  });

  it("warns when the request ends the asker, and says so when the answer does not get through", async () => {
    const mock = await open();
    jest.spyOn(mock.api.orchestrator, "answerConfirmation").mockRejectedValueOnce(new Error("down"));
    await act(async () => void mock.control.requestConfirmation({ ...stop, selfTargeted: true }));
    expect(screen.getByText("This ends the session that asked.")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Confirm" })));
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Confirm" })).toBeTruthy();
  });
});
