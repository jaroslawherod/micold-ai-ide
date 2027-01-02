// The transcript view and composer (#2061 T052): history and live entries with rich text, tool calls
// and results collapsed, status lines; the composer sends on Enter (Alt/Shift+Enter add a line) and not while disconnected.
import React from "react";
import { AccessibilityInfo, Animated, StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type ContentEntry, type PermissionChoice, type PermissionPrompt, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { CLAUDE_SETUP_DOCS_URL } from "../../../../src/platform/docs";
import { openExternalLink } from "../../../../src/platform/openLink";
import { COLUMN_WIDTH } from "../../../../src/theme/layout";
import { localeStore } from "../../../../src/i18n/localeStore";
import { enterSends } from "../../../../src/platform/composerKeys";
import { WithBar } from "../../../support/bar";
import { openChoice } from "../../../support/composer";
import { renderWithApi } from "../../../support/renderWithApi";

// Components run as native, where Enter is a new line; the web rule is the default under test.
jest.mock("../../../../src/platform/openLink", () => ({ openExternalLink: jest.fn() }));
jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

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
  const answers: { prompt: number; choice: PermissionChoice }[] = [];
  const efforts: (string | null)[] = [];
  mock.api.orchestrator.answerPermission = async (_ref, prompt, choice) => void answers.push({ prompt, choice });
  mock.api.orchestrator.setEffort = async (_ref, effort) => void efforts.push(effort);
  const send = (e: TranscriptEvent) => act(async () => [...listeners].forEach((cb) => cb(e)));
  return { mock, state, send, answers, efforts };
}

const toolPrompt = (id: number, toolUseId: string, alwaysAllow?: string): PermissionPrompt => ({
  id,
  tool_use_id: toolUseId,
  tool_name: "Bash",
  input_preview: '{"command":"npm test"}',
  ask: { kind: "tool" },
  ...(alwaysAllow ? { always_allow: alwaysAllow } : {}),
});

async function show(mock = createMockApi()) {
  const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} /></WithBar>, mock);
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
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.mocked(enterSends).mockReturnValue(true);
  });

  // BUG-2514: the bar says Running only while the session reports `working`.
  it.each([
    ["working", "Running"],
    ["idle", "Idle"],
    [undefined, "Idle"],
  ] as const)("shows the state of a session whose state is %s as %s", async (sessionState, word) => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} {...(sessionState ? { sessionState } : {})} /></WithBar>, mock);
    await view;
    await send({ type: "opened", entries: [e(1, "text", "restored history")] });
    expect(within(screen.getByTestId("status-pill")).getByText(word)).toBeTruthy();
  });

  // #3104: an endless animation in the bar makes WebKit without a GPU repaint the window on every frame.
  it("says Running with a still dot", async () => {
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(false);
    // Only the pulse is a sequence; the loading spinner loops too.
    const pulse = jest.spyOn(Animated, "sequence");
    const { mock, send } = scripted();
    const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} sessionState="working" /></WithBar>, mock);
    await view;
    await send({ type: "opened", entries: [] });
    expect(within(screen.getByTestId("status-pill")).getByText("Running")).toBeTruthy();
    expect(pulse).not.toHaveBeenCalled();
    jest.restoreAllMocks();
  });

  it("shows the history, then a live entry without a reload", async () => {
    const { mock, send } = scripted();
    await show(mock);
    expect(screen.getByText("Opening the transcript…")).toBeTruthy();
    await send({ type: "opened", entries: [e(1, "text", "hi", "user")] });
    expect(screen.getByText("hi")).toBeTruthy();
    // The role has an accessible name, not a caption line (2296 FR-001).
    expect(screen.queryByText("You")).toBeNull();
    expect(screen.getByLabelText("You")).toBeTruthy();
    await send({ type: "entries", entries: [e(2, "text", "hello there")] });
    expect(screen.getByText("hello there")).toBeTruthy();
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(2);
  });

  // #2205: a signed-out Claude Code answers "Not logged in · Please run /login", which a structured
  // transcript cannot do: the entry says how to sign in instead; an ordinary answer says nothing.
  it("says how to sign in under an answer marked sign_in_needed", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "fine")] });
    expect(screen.queryByTestId("transcript-sign-in-needed")).toBeNull();
    await send({ type: "entries", entries: [{ ...e(2, "text", "Not logged in · Please run /login"), sign_in_needed: true }] });
    expect(screen.getByTestId("transcript-sign-in-needed")).toHaveTextContent(/not signed in.*claude auth login.*-c daemon-0 -- claude auth login/);
  });

  it("keeps the sign-in notice to the width of prose (3069 FR-201)", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [{ ...e(1, "text", "Not logged in · Please run /login"), sign_in_needed: true }] });
    expect(StyleSheet.flatten(screen.getByTestId("transcript-sign-in").props.style)).toMatchObject({ maxWidth: COLUMN_WIDTH });
  });

  // #1952 FR-008: the sign-in notice carries the link to the docs on setting Claude Code up.
  it("links the sign-in notice to the Claude Code setup docs", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [{ ...e(1, "text", "Not logged in · Please run /login"), sign_in_needed: true }] });
    const link = screen.getByRole("link", { name: "How to set up Claude Code on a daemon" });
    await act(async () => fireEvent.press(link));
    expect(openExternalLink).toHaveBeenCalledWith(CLAUDE_SETUP_DOCS_URL);
  });

  // 2198 M4 (FR-010): a CLI that exited mid-turn leaves a note in the user's language, not an empty line.
  it("says the agent stopped mid-turn under a cli_exited outcome", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "fine")] });
    expect(screen.queryByTestId("transcript-cli-exited")).toBeNull();
    await send({ type: "entries", entries: [{ ...e(2, "status", ""), role: "system", turn_end: true, cli_exited: true }] });
    expect(screen.getByTestId("transcript-cli-exited")).toHaveTextContent("The agent stopped before it finished its turn.");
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

  // 2377 T012 (FR-014): the user's own message renders as markdown, inside the user bubble.
  it("names the pictures a message was sent with, and nothing under one without (#3520)", async () => {
    const api = scripted();
    await show(api.mock);
    await api.send({ type: "opened", entries: [{ ...e(1, "text", "Look at these", "user"), attachments: ["a.png", "b.jpg"] }, e(2, "text", "And this", "user")] });
    const lists = screen.getAllByTestId("transcript-attachments");
    expect(lists).toHaveLength(1);
    expect(within(lists[0]!).getByText("a.png")).toBeTruthy();
    expect(within(lists[0]!).getByText("b.jpg")).toBeTruthy();
  });

  it("renders the user's own message as markdown", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "| a | b |\n|---|---|\n| 1 | 2 |\n\n```sh\nls\n```", "user")] });
    const bubble = screen.getByLabelText("You");
    expect(within(bubble).getByTestId("md-table")).toBeTruthy();
    expect(within(bubble).getByTestId("md-code-block")).toHaveTextContent("ls");
  });

  it("opens again after a refusal once the connection is back", async () => {
    const { mock, state, send } = scripted();
    await show(mock);
    await send({ type: "refused", code: "timeout" });
    expect(screen.getByText("The transcript could not be opened. The orchestrator took too long to answer.")).toBeTruthy();
    await act(async () => mock.control.dropConnection());
    await act(async () => mock.control.restoreConnection());
    expect(state.opens).toBe(2);
  });

  it("shows a tool call and its result as one collapsed card, and a status line", async () => {
    const { mock, send } = scripted();
    await show(mock);
    const call = { ...e(1, "tool_call", "Bash: ls -la"), tool_use_id: "t1" };
    await send({ type: "opened", entries: [call, { ...e(2, "tool_result", "total 0"), tool_use_id: "t1" }, e(3, "status", "Compacted", "system")] });
    expect(screen.queryByText("total 0")).toBeNull();
    expect(screen.getByText("Compacted")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Show details" })).toBeNull();
    const cards = screen.getAllByRole("button", { name: "Bash, Done" });
    expect(cards).toHaveLength(1);
    expect(cards[0]!.props.accessibilityState).toMatchObject({ expanded: false });
    await act(async () => fireEvent.press(cards[0]!));
    expect(screen.getByText("Bash: ls -la")).toBeTruthy();
    expect(screen.getByText("total 0")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Bash, Done" }).props.accessibilityState).toMatchObject({ expanded: true });
  });

  it("shows a call without a result as running, then done, in the same card", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [{ ...e(1, "tool_call", 'Bash {"command":"npm test"}'), tool_use_id: "t1" }] });
    expect(screen.getByRole("button", { name: "Bash, Running" }).props.accessibilityState).toMatchObject({ busy: true });
    expect(screen.getByText("npm test")).toBeTruthy();
    await send({ type: "entries", entries: [{ ...e(2, "tool_result", "ok", "system"), tool_use_id: "t1" }] });
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Bash, Done" })).toBeTruthy();
  });

  it("shows a result whose call is not drawn as a card of its own, failed when an error", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [{ ...e(1, "tool_result", "boom", "system"), tool_use_id: "gone", is_error: true }] });
    expect(screen.getByRole("button", { name: "Tool result, Failed" })).toBeTruthy();
  });

  // #2381 M5.3 (US4 scenario 3): what works is folded, what failed is open.
  it("folds the tool cards and leaves only a failed one open", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({
      type: "opened",
      entries: [
        { ...e(1, "tool_call", 'Bash {"command":"a"}'), tool_use_id: "t1" },
        { ...e(2, "tool_result", "fine", "system"), tool_use_id: "t1" },
        { ...e(3, "tool_call", 'Bash {"command":"b"}'), tool_use_id: "t2" },
        { ...e(4, "tool_result", "broken", "system"), tool_use_id: "t2", is_error: true },
      ],
    });
    expect(screen.queryByText("fine")).toBeNull();
    expect(screen.getByText("broken")).toBeTruthy();
  });

  it("gives the conversation and the composer the whole width (3069 FR-201)", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "hello")] });
    const column = StyleSheet.flatten(screen.getByTestId("transcript-scroll").props.contentContainerStyle) as Record<string, unknown>;
    expect(column.width).toBe("100%");
    expect(column.maxWidth).toBeUndefined();
    expect(column.alignSelf).toBeUndefined();
    for (const id of ["composer", "composer-notes", "composer-scroll", "composer-box"]) {
      const style = StyleSheet.flatten(screen.getByTestId(id).props.style) as Record<string, unknown>;
      expect(style.maxWidth).toBeUndefined();
      expect(style.alignSelf).toBeUndefined();
      expect(style.width ?? "100%").toBe("100%");
    }
  });

  it("says a lost connection in a banner above the conversation", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "hello")] });
    expect(screen.queryByTestId("transcript-banner")).toBeNull();
    await send({ type: "disconnected" });
    const banner = screen.getByTestId("transcript-banner");
    expect(within(banner).getByRole("alert")).toBeTruthy();
    expect(banner).toHaveTextContent(/Connection lost\. The transcript continues when it is back\./);
    expect(within(screen.getByTestId("transcript-scroll")).queryByTestId("transcript-banner")).toBeNull();
    const order = screen.getAllByTestId(/^transcript-(banner|scroll)$/).map((n) => n.props.testID);
    expect(order).toEqual(["transcript-banner", "transcript-scroll"]);
    expect(screen.getByText("hello")).toBeTruthy();
  });

  it("an empty session says so and what to do next", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [] });
    expect(screen.getByText("This session has no content yet.")).toBeTruthy();
    expect(screen.getByText("Write a prompt below to start.")).toBeTruthy();
  });

  it("draws one avatar per run of assistant entries", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [e(1, "text", "q", "user"), e(2, "text", "a"), { ...e(3, "tool_call", "Bash {}"), tool_use_id: "t1" }, e(4, "text", "more"), e(5, "text", "q2", "user"), e(6, "text", "b")] });
    expect(screen.getAllByTestId("avatar-mark", { includeHiddenElements: true })).toHaveLength(2);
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
    expect(screen.getByTestId("transcript-banner")).toHaveTextContent(/The transcript could not be opened\./);
    await send({ type: "refused", code: "daemon_unreachable" });
    expect(screen.getByText("The transcript could not be opened. The daemon holding this session cannot be reached.")).toBeTruthy();
    await send({ type: "refused", code: "from_a_newer_orchestrator" as never });
    expect(screen.getByText("The transcript could not be opened. The request was refused.")).toBeTruthy();
    await send({ type: "closed" });
    expect(screen.getByText("This transcript has ended.")).toBeTruthy();
  });

  // #2208: Enter sends, Alt+Enter and Shift+Enter add a line, Ctrl/Cmd+Enter still sends.
  it("sends the prompt on Enter and clears the box; Ctrl/Cmd+Enter send too", async () => {
    const { mock, state, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [] });
    const press = (nativeEvent: Record<string, unknown>) =>
      act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter", ...nativeEvent }, preventDefault: () => undefined }));
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "fix the test"));
    await press({});
    expect(state.prompts).toEqual(["fix the test"]);
    await settle();
    expect(screen.getByLabelText("Prompt").props.value).toBe("");
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "again"));
    await press({ ctrlKey: true });
    await settle();
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "third"));
    await press({ metaKey: true });
    expect(state.prompts).toEqual(["fix the test", "again", "third"]);
  });

  it("does not send on Alt+Enter or Shift+Enter, on an empty draft, or while an IME composes", async () => {
    const { mock, state, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [] });
    const prevent = jest.fn();
    const press = (nativeEvent: Record<string, unknown>) =>
      act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter", ...nativeEvent }, preventDefault: prevent }));
    await press({});
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "   "));
    await press({});
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "ab"));
    await press({ isComposing: true });
    await press({ keyCode: 229 });
    prevent.mockClear();
    await press({ shiftKey: true });
    expect(prevent).not.toHaveBeenCalled(); // the field's own newline
    await act(async () => fireEvent(screen.getByLabelText("Prompt"), "selectionChange", { nativeEvent: { selection: { start: 1, end: 1 } } }));
    await press({ altKey: true });
    expect(prevent).toHaveBeenCalledTimes(1);
    expect(screen.getByLabelText("Prompt").props.value).toBe("a\nb");
    expect(state.prompts).toEqual([]);
  });

  it("on a touch-only device or native, Enter adds a line and only Send sends", async () => {
    jest.mocked(enterSends).mockReturnValue(false);
    const { mock, state, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [] });
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "hello"));
    await act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter" }, preventDefault: () => undefined }));
    expect(state.prompts).toEqual([]);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Send" })));
    expect(state.prompts).toEqual(["hello"]);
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
    expect(screen.getByText(/^The prompt was not sent\. /)).toBeTruthy();
    expect(screen.getByLabelText("Prompt").props.value).toBe("late");
  });

  it("says why a prompt was refused when its session did not start (BUG-2216)", async () => {
    const { mock, send } = scripted();
    mock.api.orchestrator.sendPrompt = async () => {
      throw new ApiError("refused", "session_not_started");
    };
    await show(mock);
    await send({ type: "opened", entries: [] });
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "after the restart"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Send" })));
    await settle();
    expect(screen.getByText(/The session did not start, so the prompt was not sent\. The session shows why\./)).toBeTruthy();
    expect(screen.queryByText("The daemon refused the request.")).toBeNull();
  });

  it("sends through the mock agent and shows its echo (the mock API end to end)", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "structured")!;
    const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={s.id} /></WithBar>, mock);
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
    expect(screen.getByRole("button", { name: "x, W toku" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Wyślij" })).toBeTruthy();
    expect(screen.getByLabelText("Polecenie")).toBeTruthy();
  });

  // #2061 T057 (US3 scenario 2): permission prompts and the effort picker.
  it("shows a pending prompt under its tool call and sends the chosen answer", async () => {
    const { mock, send, answers } = scripted();
    await show(mock);
    const call = { ...e(2, "tool_call", "Bash {}"), tool_use_id: "toolu_1" };
    await send({ type: "opened", entries: [e(1, "text", "run the tests"), call, e(3, "text", "later")], prompts: [toolPrompt(7, "toolu_1", 'Bash: "npm test"')] });
    const order = screen.getAllByTestId(/transcript-entry|permission-card/).map((n) => n.props.testID);
    expect(order).toEqual(["transcript-entry", "transcript-entry", "permission-card", "transcript-entry"]);
    expect(screen.getByText("Bash asks for permission")).toBeTruthy();
    expect(screen.getByText('Always allow adds this rule for the session: Bash: "npm test"')).toBeTruthy();
    await act(async () => fireEvent.changeText(screen.getByLabelText("Message for the agent (optional)"), "use the test db"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Deny" })));
    await settle();
    expect(answers).toEqual([{ prompt: 7, choice: { kind: "deny", message: "use the test db" } }]);
  });

  it("marks a prompt answered once resolved and offers nothing more", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [], prompts: [toolPrompt(7, "toolu_x")] });
    expect(screen.queryByRole("button", { name: "Always allow" })).toBeNull();
    await send({ type: "permission_resolved", prompt: 7, resolution: "allowed" });
    expect(screen.getByTestId("permission-resolution").props.children).toBe("Allowed.");
    expect(screen.queryByRole("button", { name: "Allow" })).toBeNull();
  });

  it("answers a plan and a question prompt", async () => {
    const { mock, send, answers } = scripted();
    await show(mock);
    const plan: PermissionPrompt = { id: 1, tool_name: "ExitPlanMode", input_preview: "{}", ask: { kind: "plan_approval", plan: "Fix the login test first." } };
    const question: PermissionPrompt = {
      id: 2,
      tool_name: "AskUserQuestion",
      input_preview: "{}",
      ask: { kind: "question", questions: [{ header: "Db", text: "Which one?", multi_select: false, options: [{ label: "pg", description: "" }, { label: "sqlite", description: "" }] }] },
    };
    await send({ type: "opened", entries: [], prompts: [plan, question] });
    expect(screen.getByText("Fix the login test first.")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Approve and accept edits" })));
    expect(screen.getByRole("button", { name: "Answer" }).props.accessibilityState?.disabled).toBe(true);
    await act(async () => fireEvent.press(screen.getByLabelText("sqlite")));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Answer" })));
    await settle();
    expect(answers).toEqual([
      { prompt: 1, choice: { kind: "approve_plan", accept_edits: true } },
      { prompt: 2, choice: { kind: "answer", answers: [{ labels: ["sqlite"] }] } },
    ]);
  });

  // 2487: an AskUserQuestion call is one question card, answerable while its prompt is pending.
  const ASK = 'AskUserQuestion {"questions":[{"question":"Which db?","header":"Db","multiSelect":false,"options":[{"label":"pg","description":"Postgres"},{"label":"sqlite"}]}]}';
  const askPrompt: PermissionPrompt = {
    id: 9,
    tool_use_id: "q1",
    tool_name: "AskUserQuestion",
    input_preview: ASK,
    ask: { kind: "question", questions: [{ header: "Db", text: "Which db?", multi_select: false, options: [{ label: "pg", description: "Postgres" }, { label: "sqlite", description: "" }] }] },
  };
  const askCall = { ...e(1, "tool_call", ASK), tool_use_id: "q1" };

  it("draws a pending AskUserQuestion call as one answerable question card, not a row and a card (2487)", async () => {
    const { mock, send, answers } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [askCall], prompts: [askPrompt] });
    expect(screen.getAllByText("Which db?")).toHaveLength(1);
    expect(screen.getAllByTestId("permission-card")).toHaveLength(1);
    expect(screen.queryByTestId("transcript-entry")).toBeNull();
    expect(screen.queryByText(/"questions"/)).toBeNull();
    await act(async () => fireEvent.press(screen.getByLabelText("sqlite")));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Answer" })));
    await settle();
    expect(answers).toEqual([{ prompt: 9, choice: { kind: "answer", answers: [{ labels: ["sqlite"] }] } }]);
  });

  it("draws an orphaned AskUserQuestion call as the same card, read-only, saying no answer (2487)", async () => {
    const { mock, send } = scripted();
    await show(mock);
    const outcome: ContentEntry = { ...e(2, "status", "", "system"), turn_end: true, cli_exited: true };
    await send({ type: "opened", entries: [askCall, outcome] });
    expect(screen.getByText("Which db?")).toBeTruthy();
    expect(screen.getByLabelText("pg: Postgres").props.accessibilityState?.disabled).toBe(true);
    expect(screen.getByTestId("ask-status").props.children).toBe("No answer");
    expect(screen.queryByRole("button", { name: "Answer" })).toBeNull();
    expect(screen.queryByText(/"questions"/)).toBeNull();
  });

  it("draws a running call with no prompt as awaiting an answer, and a result as read-only text (2487)", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [askCall] });
    expect(screen.getByTestId("ask-status").props.children).toBe("Awaiting your answer");
    await send({ type: "entries", entries: [{ ...e(2, "tool_result", 'User answered: "Which db?"="pg"', "system"), tool_use_id: "q1" }] });
    expect(screen.getByTestId("ask-status").props.children).toBe("Done");
    expect(screen.getByText(/="pg"/)).toBeTruthy();
  });

  // 2487 matrix: where an AskUserQuestion is not drawn as a question card.
  const oneCard = () => {
    expect(screen.getAllByText("Which db?")).toHaveLength(1);
    expect(screen.queryByText(/"questions"/)).toBeNull();
  };

  it("draws one card when the prompt arrives before the call row, and when it arrives after (2487)", async () => {
    const early = scripted();
    await show(early.mock);
    await early.send({ type: "opened", entries: [] });
    await early.send({ type: "permission_requested", prompt: askPrompt });
    await early.send({ type: "entries", entries: [askCall] });
    oneCard();
    expect(screen.getAllByTestId("permission-card")).toHaveLength(1);
    expect(screen.queryByTestId("transcript-entry")).toBeNull();
    expect(screen.getByLabelText("sqlite").props.accessibilityState?.disabled).toBeFalsy();
  });

  it("draws one card when the call row is there first and the prompt follows (2487)", async () => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [askCall] });
    expect(screen.getByTestId("ask-status").props.children).toBe("Awaiting your answer");
    await send({ type: "permission_requested", prompt: askPrompt });
    oneCard();
    expect(screen.queryByTestId("ask-status")).toBeNull();
    expect(screen.getAllByTestId("permission-card")).toHaveLength(1);
  });

  it("disables the question while disconnected and answers again once reconnected (2487)", async () => {
    const { mock, send, answers } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [askCall], prompts: [askPrompt] });
    await act(async () => mock.control.dropConnection());
    expect(screen.getByLabelText("sqlite").props.accessibilityState?.disabled).toBe(true);
    await act(async () => mock.control.restoreConnection());
    await send({ type: "opened", entries: [askCall], prompts: [askPrompt] });
    oneCard();
    await act(async () => fireEvent.press(screen.getByLabelText("sqlite")));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Answer" })));
    await settle();
    expect(answers).toHaveLength(1);
  });

  it.each([
    ["withdrawn", "withdrawn"],
    ["answered in another window", "answered"],
    ["declined", "declined"],
  ] as const)("shows a %s question as ended with nothing to answer (2487)", async (_name, resolution) => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [askCall], prompts: [askPrompt] });
    await send({ type: "permission_resolved", prompt: 9, resolution });
    oneCard();
    expect(screen.getByTestId("permission-resolution")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Answer" })).toBeNull();
    expect(screen.getByLabelText("sqlite").props.accessibilityState?.disabled).toBe(true);
  });

  it("ends a pending question when its turn ends: no Running, no answer (2487)", async () => {
    const { mock, send } = scripted();
    await show(mock);
    const outcome: ContentEntry = { ...e(2, "status", "", "system"), turn_end: true, cli_exited: true };
    await send({ type: "opened", entries: [askCall], prompts: [askPrompt] });
    await send({ type: "permission_resolved", prompt: 9, resolution: "withdrawn" });
    await send({ type: "entries", entries: [outcome] });
    oneCard();
    expect(screen.getByTestId("ask-status").props.children).toBe("No answer");
    expect(screen.getByTestId("permission-resolution")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Answer" })).toBeNull();
  });

  it.each([
    ["a single option", 'AskUserQuestion {"questions":[{"question":"Which db?","options":[{"label":"pg"}]}]}'],
    ["no header, options or multiSelect", 'AskUserQuestion {"questions":[{"question":"Which db?"}]}'],
    ["a question that is not an object next to a valid one", 'AskUserQuestion {"questions":[7,{"question":"Which db?"}]}'],
  ])("draws a card, not raw JSON, for %s (2487)", async (_name, text) => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [{ ...e(1, "tool_call", text), tool_use_id: "q1" }] });
    oneCard();
    expect(screen.getByTestId("ask-status")).toBeTruthy();
  });

  it.each([
    ["malformed questions", 'AskUserQuestion {"questions":"nope"}'],
    ["a cut input", 'AskUserQuestion {"questions":[{"question":"Which d'],
    ["no input", "AskUserQuestion"],
  ])("never shows the raw input of an AskUserQuestion with %s as a bare row (2487)", async (_name, text) => {
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [{ ...e(1, "tool_call", text), tool_use_id: "q1" }], prompts: [{ ...askPrompt, input_preview: text, ask: { kind: "tool" } }] });
    expect(screen.getAllByTestId("permission-card")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Allow" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Deny" })).toBeTruthy();
  });

  it("shows the question of a folded subagent run, once, with its fold header (2487)", async () => {
    const { mock, send } = scripted();
    await show(mock);
    const run = { ...e(1, "tool_call", 'Task {"description":"ask","subagent_type":"Explore"}'), tool_use_id: "t1" };
    const inner = { ...askCall, seq: 2, parent_tool_use_id: "t1" };
    await send({ type: "opened", entries: [run, inner], prompts: [askPrompt] });
    expect(screen.getByTestId("spawn-group-line")).toBeTruthy();
    oneCard();
    expect(screen.getAllByTestId("permission-card")).toHaveLength(1);
    expect(screen.getByLabelText("sqlite").props.accessibilityState?.disabled).toBeFalsy();
  });

  // 2377 T013 (FR-010, US1 scenario 5): the plan on the permission card renders tables and code.
  it("renders a plan's table and code block", async () => {
    const { mock, send } = scripted();
    await show(mock);
    const plan: PermissionPrompt = { id: 1, tool_name: "ExitPlanMode", input_preview: "{}", ask: { kind: "plan_approval", plan: "| step | file |\n|---|---|\n| 1 | a.ts |\n\n```ts\nfix();\n```" } };
    await send({ type: "opened", entries: [], prompts: [plan] });
    expect(screen.getByTestId("md-table")).toBeTruthy();
    expect(screen.getByTestId("md-code-block")).toHaveTextContent("fix();");
  });

  it("says so when an answer is refused", async () => {
    const { mock, send } = scripted();
    mock.api.orchestrator.answerPermission = () => Promise.reject(new ApiError("refused", "not_found"));
    await show(mock);
    await send({ type: "opened", entries: [], prompts: [toolPrompt(7, "toolu_x")] });
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Allow" })));
    await settle();
    expect(screen.getByTestId("permission-failure")).toHaveTextContent(/The answer was not delivered\. \S/);
  });

  it("switches the effort, and back to the default", async () => {
    const { mock, send, efforts } = scripted();
    const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} effort="high" /></WithBar>, mock);
    await view;
    await act(async () => {});
    await send({ type: "opened", entries: [] });
    // The effort chip opens the levels (2174 FR-028).
    const pick = async (level: string) => {
      await openChoice("effort");
      await act(async () => fireEvent.press(screen.getByTestId(`composer-menu-effort-${level.toLowerCase()}`)));
      await settle();
    };
    await pick("Max");
    await pick("Default");
    expect(efforts).toEqual(["max", null]);
    expect(screen.getByRole("button", { name: /Effort: High( ·|$)/ })).toBeTruthy();
  });

  // #2296 FR-007 (T029-T031): a subagent run is a group line (type, entries, state); a prompt inside
  // it shows while folded, attention-styled, with the same actions.
  it("shows a subagent as a group line and its prompt while folded, attention-styled", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "structured")!;
    const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={s.id} /></WithBar>, mock);
    await view;
    await act(async () => {});
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "subagent permission"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Send" })));
    await settle();
    expect(screen.getByTestId("spawn-group-line").props.children).toBe("Explore subagent · 2 entries · running");
    expect(screen.queryByText("Running the tests.")).toBeNull();
    expect(screen.getByTestId("permission-attention").props.children).toBe("Needs your answer");
    expect(screen.getByRole("button", { name: "Allow" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Always allow" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Deny" })).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Show the run (2 entries)" })));
    expect(screen.getByText("Running the tests.")).toBeTruthy();
  });

  it("names a failed and an untyped run on the group line", async () => {
    const { mock, send } = scripted();
    await show(mock);
    const call = (seq: number, id: string, text: string, parent?: string) => ({ ...e(seq, "tool_call", text), tool_use_id: id, ...(parent ? { parent_tool_use_id: parent } : {}) });
    await send({
      type: "opened",
      entries: [call(1, "a", "Task {}"), { ...e(2, "text", "inside"), parent_tool_use_id: "a" }, { ...e(3, "tool_result", "boom"), tool_use_id: "a", is_error: true }],
    });
    expect(screen.getByTestId("spawn-group-line").props.children).toBe("Agent subagent · 1 entry · failed");
  });

  it("asks for permission and continues once allowed (the mock API end to end)", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "structured")!;
    const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={s.id} /></WithBar>, mock);
    await view;
    await act(async () => {});
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "run tests, ask permission"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Send" })));
    await settle();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Allow" })));
    await settle();
    expect(screen.getByText("Allowed.")).toBeTruthy();
    expect(screen.getByText("Tests passed.")).toBeTruthy();
  });

  it("shows a finished assistant message once: the turn's result line does not repeat it as plain text (#2350)", async () => {
    const { mock, send } = scripted();
    await show(mock);
    const text = "Done: **two** items";
    await send({
      type: "opened",
      entries: [
        { seq: 1, role: "assistant", kind: "text", text },
        { seq: 2, role: "system", kind: "status", text, turn_end: true },
      ],
    });
    expect(screen.getAllByText(/two/)).toHaveLength(1);
    expect(screen.queryByText(text)).toBeNull();
  });

  it("shows the prompt card and effort picker in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { mock, send } = scripted();
    await show(mock);
    await send({ type: "opened", entries: [], prompts: [toolPrompt(7, "toolu_x")] });
    expect(screen.getByRole("button", { name: "Zezwól" })).toBeTruthy();
    expect(screen.getByText("Bash prosi o pozwolenie")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Wysiłek: Domyślny/ })).toBeTruthy();
  });
});
