// #2816 (US4, FR-007): a coordinator's first write to a repository's issues waits for the user, who
// sees all of what is sent and what else an allow covers.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ConfirmationHost } from "../../../src/features/sessions/ConfirmationHost";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

const BODY = "It sticks.\n\n<img src=x> {repository} **and** more\n" + "a long line ".repeat(400);
const filing = {
  daemon: daemonId("d1"),
  operation: "create_issue" as const,
  target: "octo/app",
  requester: "Planner",
  issue: { repository: "octo/app", title: "Broken door", body: BODY },
};
const comment = { ...filing, operation: "comment_on_issue" as const, issue: { ...filing.issue, number: 41 } };
const COVERS = "Confirming also covers every issue and comment this session later writes to octo/app.";

async function open(role?: "viewer") {
  const mock = createMockApi();
  if (role) mock.control.setRole(role);
  await renderWithApi(<ConfirmationHost />, mock).view;
  return mock;
}

describe("the confirmation of a coordinator's issue write", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows an issue's repository, title and whole text, and what an allow covers", async () => {
    const mock = await open();
    await act(async () => void mock.control.requestConfirmation(filing));
    expect(screen.getByText("Planner wants to file an issue in octo/app.")).toBeTruthy();
    expect(screen.getByText("Broken door")).toBeTruthy();
    expect(screen.getByTestId("confirmation-issue-body").props.children).toBe(BODY);
    expect(screen.getByText(COVERS)).toBeTruthy();
    expect(screen.getByText("Tool: create_issue")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Confirm" })));
    expect(mock.control.confirmationAnswers()).toEqual([{ id: 1, allow: true }]);
  });

  it("shows a comment with the number and title of its issue", async () => {
    const mock = await open();
    await act(async () => void mock.control.requestConfirmation(comment));
    expect(screen.getByText("Planner wants to comment on issue #41 in octo/app.")).toBeTruthy();
    expect(screen.getByText("Broken door")).toBeTruthy();
    expect(screen.getByTestId("confirmation-issue-body").props.children).toBe(BODY);
    expect(screen.getByText(COVERS)).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Deny" })));
    expect(mock.control.confirmationAnswers()).toEqual([{ id: 1, allow: false }]);
  });

  it("says that an issue has no text", async () => {
    const mock = await open();
    await act(async () => void mock.control.requestConfirmation({ ...filing, issue: { ...filing.issue, body: "" } }));
    expect(screen.getByTestId("confirmation-issue-body").props.children).toBe("(no text)");
  });

  it.each([filing, comment])("asks no viewer ($operation)", async (request) => {
    const mock = await open("viewer");
    await act(async () => void mock.control.requestConfirmation(request));
    expect(screen.queryByTestId("confirmation-dialog")).toBeNull();
  });

  it("covers nothing more for any other request", async () => {
    const mock = await open();
    await act(async () => void mock.control.requestConfirmation({ ...filing, operation: "stop_session", target: "fix", issue: undefined }));
    expect(screen.queryByText(/also covers/)).toBeNull();
    expect(screen.queryByTestId("confirmation-issue-body")).toBeNull();
  });
});
