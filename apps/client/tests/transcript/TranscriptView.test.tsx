// The transcript view and composer (#2061 T052): history and live entries with rich text, tool calls
// and results collapsed, status lines; the composer sends on Ctrl/Cmd+Enter and not while disconnected.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type ContentEntry, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../src/features/transcript/TranscriptView";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

/** A mock whose transcript events the test sends; `opens` counts `openTranscript` calls. */
function scripted() {
  const mock = createMockApi();
  const listeners = new Set<(e: TranscriptEvent) => void>();
  const state = { opens: 0, closes: 0, prompts: [] as string[] };
  mock.api.orchestrator.openTranscript = () => {
    state.opens += 1;
    return {
      close: () => void (state.closes += 1),
      onEvent: (cb) => {
        listeners.add(cb);
        return () => listeners.delete(cb);
      },
    };
  };
  mock.api.orchestrator.sendPrompt = async (_ref, text) => void state.prompts.push(text);
  const send = (e: TranscriptEvent) => act(async () => [...listeners].forEach((cb) => cb(e)));
  return { mock, state, send };
}

async function show(mock = createMockApi()) {
  const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} />, mock);
  await view;
  await act(async () => {});
}

/** Lets a settled prompt's handlers run. */
const settle = () =>
  act(async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  });

const e = (seq: number, kind: ContentEntry["kind"], text: string, role: ContentEntry["role"] = "assistant"): ContentEntry => ({ seq, role, kind, text });

describe("TranscriptView", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the history, then a live entry without a reload", async () => {
    const { mock, send } = scripted();
    await show(mock);
    expect(screen.getByText("Opening the transcript…")).toBeTruthy();
    await send({ type: "opened", entries: [e(1, "text", "hi", "user")] });
    expect(screen.getByText("hi")).toBeTruthy();
    expect(screen.getByText("You")).toBeTruthy();
    await send({ type: "entries", entries: [e(2, "text", "hello there")] });
    expect(screen.getByText("hello there")).toBeTruthy();
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(2);
  });

  it("renders markdown: headings, code blocks, list items, bold and inline code", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "# Plan\n\nRun **this** and `ls`:\n\n```sh\nmise run gate\n```\n\n- one\n- two")] });
    expect(screen.getByRole("header", { name: "Plan" })).toBeTruthy();
    expect(screen.getByText("this")).toBeTruthy();
    expect(screen.getByText("ls")).toBeTruthy();
    expect(screen.getByTestId("md-code-block")).toHaveTextContent("mise run gate");
    expect(screen.getAllByTestId("md-list-item")).toHaveLength(2);
  });

  it("numbers a list from its first number", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "1. run\n1. fix\n1. push")] });
    const items = screen.getAllByTestId("md-list-item");
    ["1. run", "2. fix", "3. push"].forEach((text, i) => expect(items[i]).toHaveTextContent(text));
  });

  it("numbers a nested list on its own", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "1. Build\n   1. fetch\n   2. compile\n   - note\n2. Test")] });
    const items = screen.getAllByTestId("md-list-item");
    ["1. Build", "1. fetch", "2. compile", "• note", "2. Test"].forEach((text, i) => expect(items[i]).toHaveTextContent(text));
  });

  it("opens again after a refusal once the connection is back", async () => {
    const { mock, state, send } = scripted();
    await show(mock);
    await send({ type: "refused", code: "timeout" });
    expect(screen.getByText("The orchestrator took too long to answer.")).toBeTruthy();
    await act(async () => mock.control.dropConnection());
    await act(async () => mock.control.restoreConnection());
    expect(state.opens).toBe(2);
  });

  it("shows a tool call and its result collapsed, and a status line", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "tool_call", "Bash: ls -la"), e(2, "tool_result", "total 0"), e(3, "status", "Compacted", "system")] });
    expect(screen.queryByText("Bash: ls -la")).toBeNull();
    expect(screen.queryByText("total 0")).toBeNull();
    expect(screen.getByText("Compacted")).toBeTruthy();
    const toggles = screen.getAllByRole("button", { name: "Show details" });
    expect(toggles).toHaveLength(2);
    await act(async () => fireEvent.press(toggles[0]!));
    expect(screen.getByText("Bash: ls -la")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Hide details" })).toBeTruthy();
  });

  it("opens again on a reset", async () => {
    const { mock, state, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "old")] });
    await send({ type: "reset" });
    expect(state.opens).toBe(2);
    expect(screen.queryByText("old")).toBeNull();
  });

  it("says so when the transcript was refused or ended", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "refused", code: "refused", reason: "not_authorized" });
    expect(screen.getByText("The transcript could not be opened.")).toBeTruthy();
    await send({ type: "refused", code: "daemon_unreachable" });
    expect(screen.getByText("The daemon holding this session cannot be reached.")).toBeTruthy();
    await send({ type: "refused", code: "from_a_newer_orchestrator" as never });
    expect(screen.getByText("The request was refused.")).toBeTruthy();
    await send({ type: "closed" });
    expect(screen.getByText("This transcript has ended.")).toBeTruthy();
  });

  it("sends the prompt on Ctrl+Enter or Cmd+Enter and clears the box; Enter alone does not send", async () => {
    const { mock, state, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [] });
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "fix the test"));
    await act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter" } }));
    expect(state.prompts).toEqual([]);
    await act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter", ctrlKey: true }, preventDefault: () => undefined }));
    expect(state.prompts).toEqual(["fix the test"]);
    await settle();
    expect(screen.getByLabelText("Prompt").props.value).toBe("");
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "again"));
    await act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter", metaKey: true }, preventDefault: () => undefined }));
    expect(state.prompts).toEqual(["fix the test", "again"]);
  });

  it("does not send while disconnected, and says why", async () => {
    const { mock, state, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [] });
    await act(async () => mock.control.dropConnection());
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "hello"));
    expect(screen.getByRole("button", { name: "Send" })).toBeDisabled();
    expect(screen.getByText("Prompts cannot be sent while disconnected.")).toBeTruthy();
    await act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter", ctrlKey: true } }));
    expect(state.prompts).toEqual([]);
  });

  it("shows a translated line when a prompt is refused, and keeps the text", async () => {
    const { mock, send } = scripted();
    mock.api.orchestrator.sendPrompt = async () => {
      throw new ApiError("refused", "session_ended");
    };
    await show(mock);
    await send({ type: "opened", entries: [] });
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "late"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Send" })));
    await settle();
    expect(screen.getByText("The prompt was not sent.")).toBeTruthy();
    expect(screen.getByLabelText("Prompt").props.value).toBe("late");
  });

  it("sends through the mock agent and shows its echo (the mock API end to end)", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "structured")!;
    const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={s.id} />, mock);
    await view;
    await act(async () => {});
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "ping"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Send" })));
    await settle();
    expect(screen.getByText("Echo: ping")).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "tool_call", "x")] });
    expect(screen.getByRole("button", { name: "Pokaż szczegóły" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Wyślij" })).toBeTruthy();
    expect(screen.getByLabelText("Polecenie")).toBeTruthy();
  });
});
