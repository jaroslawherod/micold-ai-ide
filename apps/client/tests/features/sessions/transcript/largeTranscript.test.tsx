// #2249: opening a long transcript renders only its tail, so open-to-first-content does not grow with
// the history; older entries are one "Show earlier" press away.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId, projectId, sessionId, type ContentEntry, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };
const TOTAL = 3000;

/** A long history of alternating prompts, replies and tool calls with their results. */
function history(total: number): ContentEntry[] {
  return Array.from({ length: total }, (_, i): ContentEntry => {
    const seq = i + 1;
    switch (i % 4) {
      case 0:
        return { seq, role: "user", kind: "text", text: `prompt ${seq}` };
      case 1:
        return { seq, role: "assistant", kind: "text", text: `reply **${seq}**` };
      case 2:
        return { seq, role: "assistant", kind: "tool_call", text: `Bash {"command":"ls ${seq}"}`, tool_use_id: `t${seq}` };
      default:
        return { seq, role: "user", kind: "tool_result", text: `out ${seq}`, tool_use_id: `t${seq - 1}` };
    }
  });
}

async function openWith(entries: ContentEntry[]) {
  const mock = createMockApi();
  const listeners = new Set<(e: TranscriptEvent) => void>();
  mock.api.orchestrator.openTranscript = () => ({ close: () => {}, onEvent: (cb) => (listeners.add(cb), () => listeners.delete(cb)) });
  const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} />, mock);
  await view;
  await act(async () => {});
  await act(async () => [...listeners].forEach((cb) => cb({ type: "opened", entries })));
  return { send: (e: TranscriptEvent) => act(async () => [...listeners].forEach((cb) => cb(e))) };
}

describe("a long transcript (#2249)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("renders only the newest entries, however long the history", async () => {
    // Measured on the unbounded view: ~975 ms for 3000 entries (all drawn); bounded: ~135 ms. The entry count is the check.
    await openWith(history(TOTAL));
    expect(screen.getByText(`prompt ${TOTAL - 3}`)).toBeTruthy();
    expect(screen.getAllByTestId("transcript-entry").length).toBeLessThanOrEqual(200);
    expect(screen.queryByText("prompt 1")).toBeNull();
  });

  it("shows older entries a page at a time on request", async () => {
    await openWith(history(TOTAL));
    const before = screen.getAllByTestId("transcript-entry").length;
    await act(async () => fireEvent.press(screen.getByRole("button", { name: /^Show earlier entries/ })));
    const after = screen.getAllByTestId("transcript-entry").length;
    expect(after).toBeGreaterThan(before);
    expect(after).toBeLessThanOrEqual(2 * 200);
  });

  it("shows a short transcript whole, with no button", async () => {
    await openWith(history(40));
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(30);
    expect(screen.queryByRole("button", { name: /^Show earlier entries/ })).toBeNull();
  });

  it("keeps the window's top where it is while entries stream in", async () => {
    const { send } = await openWith(history(TOTAL));
    await send({ type: "entries", entries: [{ seq: TOTAL + 1, role: "assistant", kind: "text", text: "late news" }] });
    expect(screen.getByText("late news")).toBeTruthy();
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(151);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: /^Show earlier entries/ })));
    await send({ type: "entries", entries: [{ seq: TOTAL + 2, role: "assistant", kind: "text", text: "later news" }] });
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(302);
  });

  it("still draws the permission card of a call older than the window", async () => {
    const { send } = await openWith(history(TOTAL));
    expect(screen.queryByText("out 3")).toBeNull();
    const prompt = { id: 7, tool_use_id: "t3", tool_name: "Bash", input_preview: '{"command":"ls 3"}', ask: { kind: "tool" as const }, always_allow: "Bash" };
    await send({ type: "permission_requested", prompt });
    expect(screen.getAllByRole("button", { name: /^Allow/ }).length).toBeGreaterThan(0);
  });

  it("shows a jump-to-latest control with an unread marker while scrolled up, and hides it after the jump (#2251)", async () => {
    const { send } = await openWith(history(40));
    const scroll = screen.getByTestId("transcript-scroll");
    const metrics = (y: number, height: number) => ({ nativeEvent: { contentOffset: { x: 0, y }, contentSize: { width: 300, height }, layoutMeasurement: { width: 300, height: 500 } } });
    expect(screen.queryByTestId("transcript-jump")).toBeNull();
    await act(async () => fireEvent.scroll(scroll, metrics(200, 3000)));
    expect(screen.getByTestId("transcript-jump")).toBeTruthy();
    // The mark is an icon: hidden from assistive technology, which reads the count in the label.
    const unread = () => screen.queryByTestId("transcript-jump-unread", { includeHiddenElements: true });
    expect(unread()).toBeNull();
    await send({ type: "entries", entries: [{ seq: 41, role: "assistant", kind: "text", text: "late news" }] });
    await act(async () => fireEvent(scroll, "contentSizeChange", 300, 3100));
    expect(unread()).toBeTruthy();
    expect(screen.getByTestId("transcript-jump")).toHaveTextContent(/1 new message/);
    await send({ type: "entries", entries: [{ seq: 42, role: "assistant", kind: "text", text: "more news" }] });
    expect(screen.getByTestId("transcript-jump")).toHaveTextContent(/2 new messages/);
    await act(async () => fireEvent.press(screen.getByTestId("transcript-jump")));
    expect(screen.queryByTestId("transcript-jump")).toBeNull();
  });

  it("asks for the newest entries and fetches older ones only when they are wanted (#3522)", async () => {
    const mock = createMockApi();
    const opens: { tail: number | undefined; send(e: TranscriptEvent): Promise<void> }[] = [];
    mock.api.orchestrator.openTranscript = (_ref, options) => {
      const listeners = new Set<(e: TranscriptEvent) => void>();
      opens.push({ tail: options?.tail, send: (e) => act(async () => [...listeners].forEach((cb) => cb(e))) });
      return { close: () => {}, onEvent: (cb) => (listeners.add(cb), () => listeners.delete(cb)) };
    };
    const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} />, mock);
    await view;
    await act(async () => {});
    expect(opens.map((o) => o.tail)).toEqual([200]);
    const all = history(TOTAL);
    const opened = (kept: number): TranscriptEvent => ({ type: "opened", entries: all.slice(-kept), earlier: { entries: TOTAL - kept, tool_calls: 0, subagents: 0 } });
    await opens[0]!.send(opened(200));
    const earlier = () => screen.getByRole("button", { name: /^Show earlier entries/ });
    expect(earlier()).toHaveTextContent(String(TOTAL - 200));
    const before = screen.getAllByTestId("transcript-entry").length;
    await act(async () => fireEvent.press(earlier()));
    await act(async () => fireEvent.press(earlier()));
    // One open for the two presses; what is shown stays until the answer.
    expect(opens.map((o) => o.tail)).toEqual([200, 400]);
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(before);
    await opens[1]!.send(opened(400));
    expect(screen.getAllByTestId("transcript-entry").length).toBe(2 * before);
    expect(earlier()).toHaveTextContent(String(TOTAL - 400));
  });
});
