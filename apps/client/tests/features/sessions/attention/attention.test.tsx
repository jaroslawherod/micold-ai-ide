// #2061 T058 (US3 scenario 3): a session that needs the user is flagged on its row and listed in the
// attention list; it is notified once, when allowed, and only while not in view.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { Session, SessionId } from "@micold/protocol";
import { needsYou, toNotify } from "../../../../src/features/sessions/attention/attention";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

const row = (id: string, attention = false): Session => ({ id: id as SessionId, locationId: "l" as Session["locationId"], name: id, kind: "structured", state: "working", ...(attention ? { attention } : {}) });

describe("attention (pure)", () => {
  it("lists flagged sessions except the one in view", () => {
    const sessions = [row("a", true), row("b"), row("c", true)];
    expect(sessions.filter((s) => needsYou(s, "c" as SessionId)).map((s) => s.id)).toEqual(["a"]);
  });

  it("notifies a newly flagged session once, and the one in view only while the page is hidden", () => {
    const sessions = [row("a", true), row("b", true), row("c", true)];
    const before = new Set(["a" as SessionId]);
    expect(toNotify(before, sessions, "c" as SessionId, false).map((s) => s.id)).toEqual(["b"]);
    expect(toNotify(before, sessions, "c" as SessionId, true).map((s) => s.id)).toEqual(["b", "c"]);
  });
});

class FakeNotification {
  static permission: NotificationPermission = "granted";
  static shown: { title: string; body?: string }[] = [];
  static requestPermission = jest.fn(async () => FakeNotification.permission);
  onclick: (() => void) | null = null;
  constructor(title: string, options?: { body?: string }) {
    FakeNotification.shown.push({ title, body: options?.body });
  }
}

async function sidebar(open?: SessionId) {
  const mock = createMockApi();
  // No session waits at first, so only the daemon's flag puts one in the list (waiting ones: tests/attention/needsYou.test.ts).
  const base = await mock.api.orchestrator.getSnapshot();
  const snap = { ...base, sessions: base.sessions.map((s) => (s.state === "waiting" ? { ...s, state: "idle" as const } : s)) };
  mock.api.orchestrator.getSnapshot = async () => snap;
  const opened: string[] = [];
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Sidebar onOpenSession={(id) => opened.push(id)} open={open} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const flag = (s: Session, attention: boolean) => act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, attention } } }));
  return { snap, opened, flag, mock };
}

describe("attention list", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
    FakeNotification.shown = [];
    FakeNotification.permission = "granted";
    (globalThis as Record<string, unknown>).Notification = FakeNotification;
  });
  afterEach(() => {
    jest.restoreAllMocks();
    delete (globalThis as Record<string, unknown>).Notification;
  });

  it("flags the row, lists the session, notifies once, and opens it when pressed", async () => {
    const { snap, opened, flag } = await sidebar();
    expect(screen.queryByTestId("attention-list")).toBeNull();
    const s = snap.sessions[0]!;
    await flag(s, true);
    expect(screen.getAllByTestId("session-attention")).toHaveLength(1);
    expect(screen.getByTestId("attention-list")).toHaveTextContent(/Needs attention/);
    expect(FakeNotification.shown).toEqual([{ title: "A session needs you", body: `${s.displayName || s.name} is waiting for you.` }]);
    await flag({ ...s, state: "working" }, true);
    expect(FakeNotification.shown).toHaveLength(1);
    await act(async () => fireEvent.press(screen.getByTestId("attention-row")));
    expect(opened).toEqual([s.id]);
    await flag(s, false);
    expect(screen.queryByTestId("attention-list")).toBeNull();
  });

  it("leaves a finished worker alone, and flags and notifies it once it waits for the user (3075)", async () => {
    const { snap, mock } = await sidebar();
    const s = snap.sessions[0]!;
    const worker = (state: "done" | "waiting_on_user") =>
      act(async () =>
        mock.control.pushChange({
          kind: "upsert",
          entity: { type: "child", value: { unit: "u1", session: s.id, coordinator: "c", project: "p", workspace: [], state, last_activity: 0, prs: [], ready_to_close: false } },
        }),
      );
    await worker("done");
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, state: "waiting", attention: true } } }));
    expect(screen.queryByTestId("attention-list")).toBeNull();
    expect(screen.queryByTestId("session-attention")).toBeNull();
    expect(screen.getAllByLabelText(new RegExp(`${s.displayName || s.name}\\b.*Idle`)).length).toBeGreaterThan(0);
    expect(FakeNotification.shown).toEqual([]);
    await worker("waiting_on_user");
    expect(screen.getAllByTestId("session-attention")).toHaveLength(1);
    expect(screen.getByTestId("attention-list")).toBeTruthy();
    expect(FakeNotification.shown).toHaveLength(1);
  });

  it("does not notify the session in view, nor without permission, and offers to ask", async () => {
    FakeNotification.permission = "default";
    const mock = await sidebar();
    await mock.flag(mock.snap.sessions[1]!, true);
    expect(FakeNotification.shown).toEqual([]);
    await act(async () => fireEvent.press(screen.getByTestId("attention-allow")));
    expect(FakeNotification.requestPermission).toHaveBeenCalled();
    await screen.unmount();
    FakeNotification.permission = "granted";
    const inView = await sidebar(mock.snap.sessions[0]!.id);
    await inView.flag(inView.snap.sessions[0]!, true);
    expect(FakeNotification.shown).toEqual([]);
    expect(screen.queryByTestId("attention-list")).toBeNull();
  });

  // 3069 US8, FR-208: three until asked for the rest.
  it("lists three with the total, and shows the rest until asked to shorten", async () => {
    const { snap, flag } = await sidebar();
    for (const s of snap.sessions.slice(0, 3)) await flag({ ...s, state: "idle" }, true);
    expect(screen.getAllByTestId("attention-row")).toHaveLength(3);
    expect(screen.queryByTestId("attention-more")).toBeNull();
    for (const s of snap.sessions.slice(3, 5)) await flag({ ...s, state: "idle" }, true);
    expect(screen.getAllByTestId("attention-row")).toHaveLength(3);
    expect(screen.getByTestId("attention-count")).toHaveTextContent("5");
    expect(screen.getByTestId("attention-more")).toHaveTextContent("Show 2 more");
    await act(async () => fireEvent.press(screen.getByTestId("attention-more")));
    expect(screen.getAllByTestId("attention-row")).toHaveLength(5);
    expect(screen.getByTestId("attention-more")).toHaveTextContent("Show fewer");
    await act(async () => fireEvent.press(screen.getByTestId("attention-more")));
    expect(screen.getAllByTestId("attention-row")).toHaveLength(3);
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { snap, flag } = await sidebar();
    await flag(snap.sessions[0]!, true);
    expect(screen.getByTestId("attention-list")).toHaveTextContent(/Wymaga uwagi/);
    expect(FakeNotification.shown[0]?.title).toBe("Sesja czeka na ciebie");
  });
});
