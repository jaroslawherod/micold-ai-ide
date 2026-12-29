// #2061 T037 (US1 scenario 7): switching between two terminal sessions. Only the shown session's
// stream is open, input goes to the shown session only, and switching back resumes from the next
// unseen position of the output already on screen. M5g2 (T153): two terminal sessions side by side.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { type SessionId, type TerminalEvent, type TerminalHandle, type TerminalPosition } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SessionContent } from "../../../src/features/sessions/SessionContent";
import { usePanePair } from "../../../src/features/sessions/TerminalPanes";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { WithBar } from "../../support/bar";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

type Fake = { onData: (d: string) => void; written: string[]; on: Record<string, () => void>; blur: jest.Mock };
const mockTerms: Fake[] = [];
jest.mock("@xterm/xterm", () => ({
  Terminal: jest.fn(() => {
    const term = {
      cols: 80,
      rows: 24,
      written: [] as string[],
      open: jest.fn(),
      write(data: Uint8Array | string) {
        term.written.push(typeof data === "string" ? data : String.fromCharCode(...data));
      },
      reset: jest.fn(),
      dispose: jest.fn(),
      loadAddon: jest.fn(),
      focus: jest.fn(),
      blur: jest.fn(),
      unicode: { activeVersion: "6" },
      options: {},
      modes: { bracketedPasteMode: false },
      attachCustomKeyEventHandler: jest.fn(),
      onBinary: () => ({ dispose: jest.fn() }),
      onData(cb: (d: string) => void) {
        fake.onData = cb;
        return { dispose: jest.fn() };
      },
      // Listeners by event type, on the terminal's element and its textarea alike.
      element: { addEventListener: (type: string, cb: () => void) => void (fake.on[type] = cb), removeEventListener: jest.fn() },
      textarea: { addEventListener: (type: string, cb: () => void) => void (fake.on[type] = cb), removeEventListener: jest.fn() },
    };
    const fake: Fake = { onData: () => undefined, written: term.written, on: {}, blur: term.blur };
    mockTerms.push(fake);
    return term;
  }),
}));
// Component tests resolve the native view; the switching is the web view's.
jest.mock("../../../src/features/sessions/terminal/TerminalView", () => jest.requireActual("../../../src/features/sessions/terminal/TerminalView.web"));
jest.mock("@xterm/addon-fit", () => ({ FitAddon: jest.fn(() => ({ fit: jest.fn() })) }));
jest.mock("@xterm/addon-unicode11", () => ({ Unicode11Addon: jest.fn(() => ({})) }));

const bytes = (s: string) => Uint8Array.from(s, (c) => c.charCodeAt(0));

interface Stream {
  session: SessionId;
  from?: TerminalPosition;
  open: boolean;
  sent: string[];
  emit: (e: TerminalEvent) => void;
}

async function twoTerminals(count = 2) {
  mockTerms.length = 0;
  const mock = createMockApi();
  const orchestrator = mock.api.orchestrator;
  const snap = await orchestrator.getSnapshot();
  const location = snap.locations[0]!;
  const project = snap.projects.find((p) => p.id === location.projectId)!;
  const where = { daemon: project.daemonId, project: project.id, location: location.id };
  // Only the sessions made here are listed.
  for (const s of snap.sessions) {
    const p = snap.projects.find((x) => x.id === snap.locations.find((l) => l.id === s.locationId)?.projectId);
    if (p) await orchestrator.endSession({ daemon: p.daemonId, session: s.id });
  }
  const ids: SessionId[] = [];
  for (let i = 0; i < count; i++) ids.push(await orchestrator.createSession(where, "terminal"));
  const [a, b] = ids as [SessionId, SessionId];
  const streams: Stream[] = [];
  orchestrator.openTerminal = (ref, from): TerminalHandle => {
    const stream: Stream = { session: ref.session, from, open: true, sent: [], emit: () => undefined };
    streams.push(stream);
    return {
      write: (data) => stream.sent.push(String.fromCharCode(...data)),
      resize: () => undefined,
      close: () => void (stream.open = false),
      onOutput: (cb) => {
        stream.emit = cb;
        return () => undefined;
      },
    };
  };
  const opened: SessionId[] = [];
  const ui = (id: SessionId, mount = "first", focus = true, wide = true) => (
    <WithBar>
      <SnapshotProvider>
        <SessionContent key={mount} sessionId={id} focus={focus} wide={wide} onOpenSession={(next) => opened.push(next)} />
      </SnapshotProvider>
    </WithBar>
  );
  const { view, rerender } = renderWithApi(ui(a), mock);
  await view;
  await act(async () => {});
  const show = (id: SessionId, focus = true) => act(async () => rerender(ui(id, "first", focus)));
  // Reached by Back/Forward: the terminal does not take the keyboard (T088).
  const showFromHistory = (id: SessionId) => show(id, false);
  const showNarrow = (id: SessionId) => act(async () => rerender(ui(id, "first", true, false)));
  // Mounted anew, as opening a session through the router does.
  const remount = (id: SessionId) => act(async () => rerender(ui(id, "again")));
  const openOf = (id: SessionId) => streams.filter((s) => s.session === id && s.open);
  return { a, b, ids, show, showFromHistory, showNarrow, remount, streams, openOf, opened };
}

describe("switching sessions", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("keeps only the shown session's stream open and types into it alone", async () => {
    const { a, b, show, openOf } = await twoTerminals();
    const first = openOf(a)[0]!;
    await act(async () => first.emit({ type: "opened", epoch: 1, start: 0, pos: 0 }));
    await act(async () => first.emit({ type: "output", epoch: 1, pos: 0, data: bytes("in a ") }));

    await show(b);
    expect(openOf(a)).toEqual([]);
    expect(openOf(b)).toHaveLength(1);
    const second = openOf(b)[0]!;
    await act(async () => second.emit({ type: "opened", epoch: 1, start: 0, pos: 0 }));
    // The first terminal is still mounted (hidden): typing into it sends nothing.
    await act(async () => mockTerms[0]!.onData("x"));
    await act(async () => mockTerms[1]!.onData("y"));
    expect(first.sent).toEqual([]);
    expect(second.sent).toEqual(["y"]);
    expect(screen.getAllByTestId("terminal-view", { includeHiddenElements: true })).toHaveLength(2);
  });

  it("resumes from the next unseen position when switched back", async () => {
    const { a, b, show, openOf, streams } = await twoTerminals();
    const first = openOf(a)[0]!;
    await act(async () => first.emit({ type: "opened", epoch: 1, start: 0, pos: 0 }));
    await act(async () => first.emit({ type: "output", epoch: 1, pos: 0, data: bytes("12345") }));
    await show(b);
    await show(a);
    const again = openOf(a);
    expect(again).toHaveLength(1);
    expect(again[0]!.from).toEqual({ epoch: 1, pos: 5 });
    expect(openOf(b)).toEqual([]);
    expect(streams.filter((s) => s.session === a)).toHaveLength(2);
    // The output already on screen stays: no second terminal for the same session.
    expect(mockTerms).toHaveLength(2);
    expect(mockTerms[0]!.written).toEqual(["12345"]);
  });
});

describe("two panes side by side (M5g2 T153)", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    usePanePair.getState().setPair(null);
  });
  const shownTerminals = () => screen.queryAllByTestId("terminal-view");

  // Side by side is an item of the session's menu in the top bar (FR-008).
  const openMenu = () => act(async () => void fireEvent.press(screen.getByTestId("session-menu")));
  const menuPress = async (item: string) => {
    await openMenu();
    await act(async () => void fireEvent.press(screen.getByTestId(item)));
  };

  async function sideBySide() {
    const t = await twoTerminals(3);
    await menuPress("terminal-split-open");
    expect(await screen.findAllByTestId("terminal-split-choice")).toHaveLength(2);
    await act(async () => fireEvent.press(screen.getAllByTestId("terminal-split-choice")[0]!));
    return t;
  }

  it("is not offered while no other terminal session is listed", async () => {
    await twoTerminals(1);
    await openMenu();
    expect(screen.queryByTestId("terminal-split-open")).toBeNull();
  });

  it("shows the chosen terminal session beside the open one, both live, the open one active", async () => {
    const { a, b, openOf } = await sideBySide();
    expect(shownTerminals()).toHaveLength(2);
    expect(openOf(a)).toHaveLength(1);
    expect(openOf(b)).toHaveLength(1);
    expect(screen.getByTestId("terminal-pane-active")).toBeTruthy();
    expect(screen.getAllByTestId("terminal-pane-activate")).toHaveLength(1);
  });

  const press = (term: number, type = "pointerdown") => act(async () => mockTerms[term]!.on[type]?.());

  it("opens the other pane's session when it is pressed or typed into; the panes stay and nothing remounts", async () => {
    const { a, b, show, opened } = await sideBySide();
    await press(1);
    expect(opened).toEqual([b]);
    await press(1, "keydown");
    expect(opened).toEqual([b, b]);
    opened.length = 0;
    await press(1);
    expect(opened).toEqual([b]);
    // The route's own pane pressed opens nothing.
    await press(0);
    expect(opened).toEqual([b]);
    await show(b);
    expect(shownTerminals()).toHaveLength(2);
    expect(mockTerms).toHaveLength(2);
    await act(async () => fireEvent.press(screen.getByTestId("terminal-pane-activate")));
    expect(opened).toEqual([b, a]);
  });

  it("opens nothing when the other pane only takes focus (the window focused again)", async () => {
    const { opened } = await sideBySide();
    expect(mockTerms[1]!.on.focus).toBeUndefined();
    await press(1, "focus");
    expect(opened).toEqual([]);
  });

  it("Back from the pane the user pressed: that pane, still shown beside, gives up the keyboard (review A F1)", async () => {
    const { a, b, show, showFromHistory } = await sideBySide();
    await press(1);
    await show(b);
    expect(mockTerms[1]!.blur).not.toHaveBeenCalled();
    await showFromHistory(a);
    expect(shownTerminals()).toHaveLength(2);
    expect(mockTerms[1]!.blur).toHaveBeenCalled();
  });

  it("is neither offered nor shown in the narrow layout (review A F3)", async () => {
    const { a, showNarrow } = await sideBySide();
    await showNarrow(a);
    await openMenu();
    expect(screen.queryByTestId("terminal-split-open")).toBeNull();
    expect(screen.queryByTestId("terminal-split-close")).toBeNull();
    expect(shownTerminals()).toHaveLength(1);
  });

  it("goes back to one pane, closing the other's stream", async () => {
    const { a, b, openOf } = await sideBySide();
    await menuPress("terminal-split-close");
    expect(shownTerminals()).toHaveLength(1);
    expect(openOf(a)).toHaveLength(1);
    expect(openOf(b)).toEqual([]);
    await openMenu();
    expect(screen.getByTestId("terminal-split-open")).toBeTruthy();
  });

  it("keeps the pair when the content pane is mounted anew (opening a session pushes a route)", async () => {
    const { b, remount } = await sideBySide();
    await remount(b);
    expect(shownTerminals()).toHaveLength(2);
    await openMenu();
    expect(screen.getByTestId("terminal-split-close")).toBeTruthy();
  });

  it("shows another session alone, and the pair again on coming back to one of it", async () => {
    const { a, b, ids, show, openOf } = await sideBySide();
    await show(ids[2]!);
    expect(shownTerminals()).toHaveLength(1);
    expect(openOf(a)).toEqual([]);
    expect(openOf(b)).toEqual([]);
    await show(b);
    expect(shownTerminals()).toHaveLength(2);
    expect(openOf(a)).toHaveLength(1);
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await sideBySide();
    expect(screen.getByTestId("terminal-pane-activate")).toHaveTextContent(/^Przełącz na /);
    await openMenu();
    expect(screen.getByText("Jeden panel")).toBeTruthy();
  });
});
