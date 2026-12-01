// The content view: a structured session's live transcript (#2061 T053), a terminal session's
// terminal, and the unreachable marker.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, sessionId, type ContentEntry } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SessionContent } from "../../src/features/session/SessionContent";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

async function open(read: (n: number) => Promise<ContentEntry[]>, id = "s0-0-0") {
  const mock = createMockApi();
  let calls = 0;
  mock.api.orchestrator.readSession = () => read(++calls);
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SessionContent sessionId={sessionId(id)} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

describe("SessionContent", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const first = async (api: ReturnType<typeof createMockApi>) => (await api.api.orchestrator.getSnapshot()).sessions[0]!.id;

  it("shows a structured session's live transcript and composer (#2061 T053)", async () => {
    const mock = createMockApi();
    const id = await first(mock);
    const read = jest.fn(async () => []);
    mock.api.orchestrator.readSession = read;
    const { view } = renderWithApi(
      <SnapshotProvider>
        <SessionContent sessionId={id} />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("transcript-view")).toBeTruthy();
    expect(screen.getByText(`Hello from ${id}`)).toBeTruthy();
    expect(screen.getByLabelText("Prompt")).toBeTruthy();
    expect(read).not.toHaveBeenCalled();
  });

  it("marks a session whose daemon is unreachable", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const s = snap.sessions[0]!;
    mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, reachable: false } } });
    mock.api.orchestrator.readSession = async () => [];
    const { view } = renderWithApi(
      <SnapshotProvider>
        <SessionContent sessionId={s.id} />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("session-unreachable")).toHaveTextContent("Unreachable");
  });

  it("shows a terminal session's terminal, not a content read (#2061 T029)", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "terminal")!;
    const read = jest.fn(async () => []);
    mock.api.orchestrator.readSession = read;
    const { view } = renderWithApi(
      <SnapshotProvider>
        <SessionContent sessionId={s.id} />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("terminal-view")).toBeTruthy();
    expect(read).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "End session" })).toBeTruthy();
  });
});
