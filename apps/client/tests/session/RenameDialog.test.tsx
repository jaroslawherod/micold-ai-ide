// #2061 T033 (FR-013): renaming a session sets or clears its display name; the sidebar label is the
// display name, else the session's label, else a translated "Untitled session"; en and pl.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, daemonId, locationId, sessionId, type Session } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { LocationRow } from "../../src/components/LocationRow";
import { RenameDialog } from "../../src/features/session/RenameDialog";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

async function open(current: string, mock = createMockApi()) {
  const done = jest.fn();
  const calls: unknown[] = [];
  mock.api.orchestrator.renameSession = async (ref, name) => {
    calls.push({ ...ref, name });
  };
  const { view } = renderWithApi(
    <RenameDialog visible daemon={daemonId("d1")} session={sessionId("s9")} current={current} onDismiss={done} onRenamed={done} />,
    mock,
  );
  await view;
  return { mock, done, calls };
}

const session = (over: Partial<Session>): Session => ({
  id: sessionId("s1"),
  locationId: locationId("p#wt"),
  name: "",
  kind: "terminal",
  state: "working",
  ...over,
});

async function rowLabel(s: Session) {
  const row = { key: "p#wt", location: { id: locationId("p#wt"), projectId: "p" as never, name: "wt", branch: "", isDefault: false }, project: { id: "p" as never, daemonId: daemonId("d1"), name: "p" }, sessions: [{ key: s.id as string, session: s }] };
  const { view } = renderWithApi(<LocationRow row={row} stale={false} selected={false} onSelect={() => undefined} />);
  await view;
  return screen.getByTestId("session-row");
}

describe("RenameDialog", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("sets the typed name", async () => {
    const { calls, done } = await open("old");
    await act(async () => fireEvent.changeText(screen.getByTestId("rename-session-field"), "fix login"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Rename worktree" })));
    expect(calls).toEqual([{ daemon: "d1", session: "s9", name: "fix login" }]);
    expect(done).toHaveBeenCalled();
  });

  it("clears the name when the field is emptied", async () => {
    const { calls } = await open("old");
    await act(async () => fireEvent.changeText(screen.getByTestId("rename-session-field"), "   "));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Rename worktree" })));
    expect(calls).toEqual([{ daemon: "d1", session: "s9", name: null }]);
  });

  it("cancel renames nothing", async () => {
    const { calls, done } = await open("old");
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Cancel" })));
    expect(calls).toEqual([]);
    expect(done).toHaveBeenCalled();
  });

  it("shows a refusal translated", async () => {
    const mock = createMockApi();
    await open("old", mock);
    mock.api.orchestrator.renameSession = () => Promise.reject(new ApiError("refused", "not_renamable"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Rename worktree" })));
    expect(screen.getByRole("alert")).toHaveTextContent("A session at the project root cannot be renamed.");
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open("old");
    expect(screen.getByRole("button", { name: "Zmień nazwę worktree" })).toBeTruthy();
    expect(screen.getByLabelText("Nazwa worktree")).toBeTruthy();
  });
});

describe("session label precedence", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the display name first", async () => {
    expect(await rowLabel(session({ name: "label", displayName: "mine" }))).toHaveTextContent(/mine/);
  });

  it("falls back to the label", async () => {
    expect(await rowLabel(session({ name: "label" }))).toHaveTextContent(/label/);
  });

  it("falls back to a translated untitled label", async () => {
    expect(await rowLabel(session({}))).toHaveTextContent(/Untitled session/);
  });

  it("translates the untitled label", async () => {
    localeStore.getState().setLocale("pl");
    expect(await rowLabel(session({}))).toHaveTextContent(/Sesja bez nazwy/);
  });
});
