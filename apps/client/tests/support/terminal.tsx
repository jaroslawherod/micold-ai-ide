// The web terminal under test with xterm mocked (#2061 T026, 2174 T025): the fake terminal, and a
// mount over a scripted terminal stream. Each test file mocks the xterm modules with these fakes:
//   jest.mock("@xterm/xterm", () => ({ Terminal: jest.fn(() => require("../support/terminal").mockTerm) }));
import React from "react";
import { act } from "@testing-library/react-native";
import { daemonId, type TerminalEvent, type TerminalHandle, type TerminalPosition } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TerminalPasteAction } from "../../src/features/sessions/terminal/paste";
import { TerminalView } from "../../src/features/sessions/terminal/TerminalView.web";
import { renderWithApi } from "./renderWithApi";

type KeyHandler = (e: { type: string; key: string; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean; preventDefault?: () => void }) => boolean;
export const mockTerm = {
  cols: 80,
  rows: 24,
  written: [] as string[],
  dataCb: (() => undefined) as (data: string) => void,
  open: jest.fn(),
  write(data: Uint8Array | string) {
    this.written.push(typeof data === "string" ? data : String.fromCharCode(...data));
  },
  reset: jest.fn(),
  dispose: jest.fn(),
  loadAddon: jest.fn(),
  focus: jest.fn(),
  unicode: { activeVersion: "6" },
  options: {} as Record<string, unknown>,
  modes: { bracketedPasteMode: false },
  keyCb: (() => true) as KeyHandler,
  attachCustomKeyEventHandler(cb: KeyHandler) {
    mockTerm.keyCb = cb;
  },
  onBinary: () => ({ dispose: jest.fn() }),
  onData(cb: (d: string) => void) {
    mockTerm.dataCb = cb;
    return { dispose: jest.fn() };
  },
};
export const mockFit = { fit: jest.fn(() => Object.assign(mockTerm, { cols: 120, rows: 40 })) };
export const bytes = (s: string) => Uint8Array.from(s, (c) => c.charCodeAt(0));

export async function mount(props: { focus?: boolean } = {}) {
  mockTerm.written = [];
  const mock = createMockApi();
  const sent: { data: string; serial: number }[] = [];
  const resized: [number, number][] = [];
  let emit: (e: TerminalEvent) => void = () => undefined;
  const handle: TerminalHandle = {
    write: (data, serial) => sent.push({ data: String.fromCharCode(...data), serial }),
    resize: (cols, rows) => resized.push([cols, rows]),
    close: jest.fn(),
    onOutput: (cb) => {
      emit = cb;
      return () => undefined;
    },
  };
  const opens: (TerminalPosition | undefined)[] = [];
  mock.api.orchestrator.openTerminal = (_ref, from) => {
    opens.push(from);
    return handle;
  };
  // The session header's Paste action, which pastes into the terminal of its session (2174 FR-029).
  const { view } = renderWithApi(
    <>
      <TerminalPasteAction sessionId={"s9" as never} />
      <TerminalView daemon={daemonId("d1")} sessionId={"s9" as never} {...props} />
    </>,
    mock,
  );
  await view;
  const send = (e: TerminalEvent) => act(async () => emit(e));
  return { sent, resized, send, mock, opens };
}

