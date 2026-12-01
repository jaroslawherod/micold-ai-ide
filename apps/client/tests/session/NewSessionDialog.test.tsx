// #2061 T024: the new-session dialog: kinds from the daemon plus Terminal, disabled with a reason when
// no daemon is online, a daemon refusal shown translated with the form left open; en and pl.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type SessionId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { NewSessionDialog } from "../../src/features/session/NewSessionDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

async function open(mock = createMockApi()) {
  const created: SessionId[] = [];
  const dismissed = jest.fn();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <NewSessionDialog visible onDismiss={dismissed} onCreated={(id) => created.push(id)} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, created, dismissed };
}

describe("NewSessionDialog", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("offers Terminal and the daemon's providers, and starts the chosen kind", async () => {
    const { mock, created } = await open();
    const calls: unknown[] = [];
    const real = mock.api.orchestrator.createSession;
    mock.api.orchestrator.createSession = (where, kind) => {
      calls.push(kind);
      return real(where, kind);
    };
    expect(screen.getByRole("radio", { name: "Terminal" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "claude_code" })).toBeTruthy();
    await fireEvent.press(screen.getByRole("radio", { name: "codex" }));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(calls).toEqual([{ provider: "codex" }]);
    expect(created).toHaveLength(1);
  });

  it("is disabled with a reason when no daemon is online", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.control.pushBatch(snap.daemons.map((d) => ({ kind: "daemon-status", daemonId: d.id, status: "offline" }) as const));
    await open(mock);
    expect(screen.getByText("No daemon is online. Start one to create a session.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
  });

  it("shows a refusal translated and stays open", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.createSession = () => Promise.reject(new ApiError("refused", "not_authorized"));
    const { created, dismissed } = await open(mock);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(screen.getByRole("alert")).toHaveTextContent("You may not use this daemon.");
    expect(created).toEqual([]);
    expect(dismissed).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Start" })).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    expect(screen.getByText("Nowa sesja")).toBeTruthy();
    expect(screen.getByRole("radio", { name: "Terminal" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Uruchom" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Anuluj" })).toBeTruthy();
  });
});
