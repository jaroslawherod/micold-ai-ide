// 2174 T008 (US1 scenarios 4-5; FR-002, FR-003): "Need you: N" counts the needs-you sessions and
// opens the first of the Overview's needs-you group at press time.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { sessionId, type SessionId } from "@micold/protocol";
import { StatusBar } from "../../../../src/features/platform/navigation/StatusBar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

async function bar(open?: SessionId) {
  const mock = createMockApi();
  const snap = await mock.api.orchestrator.getSnapshot();
  const opened: SessionId[] = [];
  const { view } = renderWithApi(
    <SnapshotProvider>
      <StatusBar open={open} onOpenSession={(id) => opened.push(id)} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const push = (changes: Parameters<typeof mock.control.pushBatch>[0]) => act(async () => mock.control.pushBatch(changes));
  return { snap, opened, push };
}
const jump = () => screen.getByTestId("need-you-jump");

describe("Need you jump", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
  });
  afterEach(() => jest.restoreAllMocks());

  it("counts waiting and flagged sessions, and opens the first of them", async () => {
    const { snap, opened, push } = await bar();
    expect(jump()).toHaveTextContent("Need you: 13");
    // Session 1 (working) flagged: it is now the first needs-you session in board order.
    await push([{ kind: "upsert", entity: { type: "session", value: { ...snap.sessions[0]!, attention: true } } }]);
    expect(jump()).toHaveTextContent("Need you: 14");
    await act(async () => fireEvent.press(jump()));
    expect(opened).toEqual([snap.sessions[0]!.id]);
  });

  it("opens the next one when the first no longer needs the user", async () => {
    const { snap, opened, push } = await bar();
    await push([{ kind: "session-state", sessionId: snap.sessions[1]!.id, state: "working" }]);
    await act(async () => fireEvent.press(jump()));
    expect(opened).toEqual([sessionId("d1-p1-l2-s5")]);
  });

  it("leaves out the open session", async () => {
    const mock = await bar();
    await screen.unmount();
    const { opened } = await bar(mock.snap.sessions[1]!.id);
    expect(jump()).toHaveTextContent("Need you: 12");
    await act(async () => fireEvent.press(jump()));
    expect(opened).toEqual([sessionId("d1-p1-l2-s5")]);
  });

  it("does nothing when none remain", async () => {
    const { snap, opened, push } = await bar();
    await push(snap.sessions.filter((s) => s.state === "waiting").map((s) => ({ kind: "session-state", sessionId: s.id, state: "idle" }) as const));
    expect(jump()).toHaveTextContent("Need you: 0");
    expect(jump()).toBeDisabled();
    await act(async () => fireEvent.press(jump()));
    expect(opened).toEqual([]);
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await bar();
    expect(jump()).toHaveTextContent("Czekają na ciebie: 13");
  });
});
