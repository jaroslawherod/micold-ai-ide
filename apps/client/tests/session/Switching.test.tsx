// #2061 T037 (US1 scenario 7): switching between two terminal sessions. Only the shown session's
// stream is open, input goes to the shown session only, and switching back resumes from the next
// unseen position of the output already on screen.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { type SessionId, type TerminalEvent, type TerminalHandle, type TerminalPosition } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SessionContent } from "../../src/features/session/SessionContent";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

type Fake = { onData: (d: string) => void; written: string[] };
const mockTerms: Fake[] = [];
jest.mock("@xterm/xterm", () => ({
  Terminal: jest.fn(() => {
    const term = {
      cols: 80,
      rows: 24,
      written: [] as string[],
      onData: (_: string) => undefined as void,
      open: jest.fn(),
      write(data: Uint8Array | string) {
        term.written.push(typeof data === "string" ? data : String.fromCharCode(...data));
      },
      reset: jest.fn(),
      dispose: jest.fn(),
      loadAddon: jest.fn(),
      focus: jest.fn(),
      unicode: { activeVersion: "6" },
      options: {},
      modes: { bracketedPasteMode: false },
      attachCustomKeyEventHandler: jest.fn(),
      onBinary: () => ({ dispose: jest.fn() }),
      onData(cb: (d: string) => void) {
        fake.onData = cb;
        return { dispose: jest.fn() };
      },
    };
    const fake: Fake = { onData: () => undefined, written: term.written };
    mockTerms.push(fake);
    return term;
  }),
}));
// Component tests resolve the native view; the switching is the web view's.
jest.mock("../../src/features/terminal/TerminalView", () => jest.requireActual("../../src/features/terminal/TerminalView.web"));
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

async function twoTerminals() {
  mockTerms.length = 0;
  const mock = createMockApi();
  const orchestrator = mock.api.orchestrator;
  const snap = await orchestrator.getSnapshot();
  const location = snap.locations[0]!;
  const project = snap.projects.find((p) => p.id === location.projectId)!;
  const where = { daemon: project.daemonId, project: project.id, location: location.id };
  const a = await orchestrator.createSession(where, "terminal");
  const b = await orchestrator.createSession(where, "terminal");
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
  const ui = (id: SessionId) => (
    <SnapshotProvider>
      <SessionContent sessionId={id} />
    </SnapshotProvider>
  );
  const { view, rerender } = renderWithApi(ui(a), mock);
  await view;
  await act(async () => {});
  const show = (id: SessionId) => act(async () => rerender(ui(id)));
  const openOf = (id: SessionId) => streams.filter((s) => s.session === id && s.open);
  return { a, b, show, streams, openOf };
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
    expect(screen.getAllByTestId("terminal-view")).toHaveLength(2);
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
