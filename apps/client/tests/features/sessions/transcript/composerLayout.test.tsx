// 2174 T024 (US8 scenarios 2-3, FR-027, FR-028): the composer sits below the transcript's scroll view,
// not in it, so it stays at the pane's bottom; a hint names the send shortcut with the platform's modifier.
// 3030 US1, #2381 M5.4 (R-COMP-1): one box, the field above one row of controls with Send last, whose form follows
// the box's width, and its notes above it.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { localeStore } from "../../../../src/i18n/localeStore";
import { COMPOSER_ROW_MIN, TRANSCRIPT_LOW_HEIGHT } from "../../../../src/theme/layout";
import { enterSends } from "../../../../src/platform/composerKeys";
import { isMac } from "../../../../src/platform/keyboard";
import { boxWidth, focusPrompt, pickFromComposerMenu } from "../../../support/composer";
import { colors, shape } from "../../../../src/theme/tokens.generated";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("../../../../src/platform/keyboard", () => {
  const mac = jest.fn(() => false);
  return { isMac: mac, modKeyLabel: () => (mac() ? "Cmd" : "Ctrl") };
});
jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

async function show(effort?: string, props: Partial<React.ComponentProps<typeof TranscriptView>> = {}) {
  const mock = createMockApi();
  const efforts: (string | null)[] = [];
  let emit: (e: TranscriptEvent) => void = () => undefined;
  mock.api.orchestrator.openTranscript = () => ({ close: () => undefined, onEvent: (cb) => ((emit = cb), () => undefined) });
  mock.api.orchestrator.setEffort = async (_ref, e) => void efforts.push(e);
  const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} {...(effort ? { effort } : {})} {...props} />, mock);
  await view;
  await act(async () => {});
  await act(async () => emit({ type: "opened", entries: [{ seq: 1, role: "assistant", kind: "text", text: "hello" }] }));
  await focusPrompt();
  return { efforts, mock, emit: (e: TranscriptEvent) => act(async () => emit(e)) };
}

describe("composer layout", () => {
  afterEach(() => {
    jest.mocked(enterSends).mockReturnValue(true);
    jest.mocked(isMac).mockReturnValue(false);
    localeStore.getState().setLocale("en");
  });

  it("renders the composer outside the transcript's scroll view", async () => {
    await show();
    const scroll = screen.getByTestId("transcript-scroll");
    expect(within(scroll).getByText("hello")).toBeTruthy();
    expect(within(scroll).queryByTestId("composer")).toBeNull();
    expect(screen.getByTestId("composer")).toBeTruthy();
  });

  const buttons = () => within(screen.getByTestId("composer-actions")).getAllByRole("button").map((b) => b.props.testID);

  it("shows Model, Mode, Effort and Attach as the same chip, and no + menu that repeats them, in a wide box (R-CHIP-1)", async () => {
    await show();
    const looks = ["model-chip", "mode-chip", "effort-chip", "composer-attach", "composer-commands"].map((id) => {
      const { backgroundColor, borderRadius, minHeight, paddingHorizontal } = StyleSheet.flatten(screen.getByTestId(id).props.style);
      return { backgroundColor, borderRadius, minHeight, paddingHorizontal };
    });
    expect(looks[0]).toMatchObject({ backgroundColor: colors.light.surfaceContainer, borderRadius: shape.small });
    for (const look of looks) expect(look).toEqual(looks[0]);
    expect(screen.queryByTestId("composer-menu")).toBeNull();
    expect(screen.getByRole("button", { name: "Attach pictures" })).toHaveTextContent("Attach");
  });

  it("marks the focused field on the box's edge", async () => {
    await show();
    const edge = () => StyleSheet.flatten(screen.getByTestId("composer-box").props.style).borderColor;
    expect(edge()).toBe(colors.light.primary);
    await act(async () => fireEvent(screen.getByTestId("composer-input"), "blur"));
    expect(edge()).toBe(colors.light.outlineVariant);
  });

  it("holds the field and, under it, one row with every control in one box (3030 FR-001, FR-002)", async () => {
    await show("high");
    await boxWidth(770);
    expect(StyleSheet.flatten(screen.getByTestId("composer-box").props.style)).toMatchObject({ borderRadius: shape.large, backgroundColor: colors.light.surfaceContainerLow });
    const box = within(screen.getByTestId("composer-box"));
    expect(box.getByTestId("composer-input")).toBeTruthy();
    expect(buttons()).toEqual(["composer-attach", "composer-commands", "mode-chip", "effort-chip", "model-chip", "composer-expand", "composer-send"]);
    expect(screen.getByRole("button", { name: "Effort: High" })).toHaveTextContent("Effort: High");
    expect(screen.getByTestId("composer-attach")).toHaveTextContent("Attach");
    expect(screen.getByTestId("composer-commands")).toHaveTextContent("Commands");
    expect(screen.queryByTestId("composer-menu")).toBeNull();
  });

  it("keeps +, the model and Send in a narrow box, and the rest in + (3030 FR-002, FR-003)", async () => {
    const { efforts } = await show("high");
    await boxWidth(360);
    expect(buttons()).toEqual(["composer-menu", "model-chip", "composer-send"]);
    expect(screen.getByRole("button", { name: "Model: Default" })).toHaveTextContent(/^Default$/);
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    for (const [id, text] of [["attach", "Attach pictures"], ["commands", "Slash commands"], ["mode", "Mode: Default"], ["effort", "Effort: High"], ["expand", "Large editor"]] as const)
      expect(screen.getByTestId(`composer-menu-${id}`)).toHaveTextContent(new RegExp(text));
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu-effort")));
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu-effort-max")));
    expect(efforts).toEqual(["max"]);
  });

  it("has the row from the width in which it fits, by the box and not by the window (3030)", async () => {
    await show();
    await boxWidth(COMPOSER_ROW_MIN - 1);
    expect(screen.queryByTestId("composer-menu")).toBeTruthy();
    await boxWidth(COMPOSER_ROW_MIN);
    expect(screen.queryByTestId("composer-menu")).toBeNull();
  });

  it("keeps the same field when the form changes (3030)", async () => {
    await show();
    await act(async () => fireEvent.changeText(screen.getByTestId("composer-input"), "half"));
    const field = screen.getByTestId("composer-input");
    await boxWidth(360);
    expect(screen.getByTestId("composer-input")).toBe(field);
    expect(screen.getByTestId("composer-input").props.value).toBe("half");
  });

  it("opens the commands and the editor from + (3030)", async () => {
    await show();
    await boxWidth(360);
    await pickFromComposerMenu("composer-menu-commands");
    expect(screen.getByTestId("composer-input").props.value).toBe("/");
    expect(within(screen.getByTestId("composer-notes")).getByTestId("command-palette")).toBeTruthy();
    await pickFromComposerMenu("composer-menu-expand");
    expect(screen.getByTestId("large-editor")).toBeTruthy();
  });

  it("says everything above the box, in one order (3030 FR-005)", async () => {
    const { mock } = await show(undefined, { autoUnavailable: true });
    mock.api.orchestrator.sendPrompt = async () => {
      throw new ApiError("refused");
    };
    await act(async () => fireEvent.changeText(screen.getByTestId("composer-input"), "hello"));
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    await act(async () => fireEvent.changeText(screen.getByTestId("composer-input"), "/"));
    const notes = within(screen.getByTestId("composer-notes"));
    const order = notes.getAllByTestId(/^(composer-failed|mode-auto-unavailable|command-palette|composer-hint)$/).map((n) => n.props.testID);
    expect(order).toEqual(["composer-failed", "mode-auto-unavailable", "command-palette", "composer-hint"]);
    expect(notes.getByTestId("composer-failed").props.accessibilityRole).toBe("alert");
    expect(notes.getByTestId("composer-failed")).toHaveTextContent(/The prompt was not sent\..+/);
    const ids = screen.getAllByTestId(/^composer-(notes|box)$/).map((n) => n.props.testID);
    expect(ids).toEqual(["composer-notes", "composer-box"]);
    expect(notes.queryByTestId("composer-input")).toBeNull();
  });

  it("names the coordinator in the empty field's prompt, and only a coordinator's (3030 FR-006)", async () => {
    await show(undefined, { coordinator: "alpha" });
    expect(screen.getByTestId("composer-input").props.placeholder).toBe("Tell alpha what to do next…");
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(screen.getByTestId("composer-input").props.placeholder).toBe("Napisz, co alpha ma teraz zrobić…");
    await screen.unmount();
    localeStore.getState().setLocale("en");
    await show();
    expect(screen.getByTestId("composer-input").props.placeholder).toBe("Write a prompt.");
  });

  describe("in little height (3030 FR-005)", () => {
    const styleOf = (id: string) => StyleSheet.flatten(screen.getByTestId(id).props.style) as Record<string, number>;
    const viewHeight = (height: number) => act(async () => fireEvent(screen.getByTestId("transcript-view"), "layout", { nativeEvent: { layout: { x: 0, y: 0, width: 700, height } } }));
    const notesHeight = (height: number) => act(async () => fireEvent(screen.getByTestId("composer-notes"), "contentSizeChange", 700, height));
    const palette = () => act(async () => fireEvent.changeText(screen.getByTestId("composer-input"), "/"));

    it("keeps the notes at their content's height or 96 px, and at most half of the view", async () => {
      await show();
      await viewHeight(800);
      await notesHeight(16);
      expect(styleOf("composer-notes").minHeight).toBe(16);
      await notesHeight(300);
      expect(styleOf("composer-notes")).toMatchObject({ minHeight: 96 });
      expect(styleOf("composer-notes").flexShrink).toBeGreaterThan(styleOf("composer-scroll").flexShrink!);
      expect(styleOf("composer-notes").maxHeight).toBe((800 - 15) / 2);
      // The box is 104 px high: what a low view has less gets the notes cut, not the box.
      await boxWidth(700);
      await viewHeight(170);
      expect(styleOf("composer-notes").minHeight).toBe(170 - 5 - 104 - 5 - 1);
      await viewHeight(80);
      expect(styleOf("composer-notes").minHeight).toBe(0);
    });

    it("keeps one whole command or notice where the box leaves less, and the box its row of controls", async () => {
      const { mock } = await show();
      mock.api.orchestrator.sendPrompt = async () => {
        throw new ApiError("refused");
      };
      await boxWidth(700);
      await palette();
      await notesHeight(400);
      await viewHeight(150);
      expect(styleOf("composer-notes").minHeight).toBe(68);
      await act(async () => fireEvent.changeText(screen.getByTestId("composer-input"), "hello"));
      await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
      await notesHeight(400);
      expect(styleOf("composer-notes").minHeight).toBe(64);
      // The list of commands beside the notice: the command, which is the higher.
      await palette();
      expect(styleOf("composer-notes").minHeight).toBe(68);
      await act(async () => fireEvent.changeText(screen.getByTestId("composer-input"), "hello"));
      // A notice of one line and the status line: the notice.
      const line = StyleSheet.flatten(screen.getByTestId("composer-status").props.style).minHeight as number;
      await notesHeight(41 + 5 + line);
      expect(styleOf("composer-notes").minHeight).toBe(41);
      await notesHeight(400);
      await viewHeight(100);
      expect(styleOf("composer-notes").minHeight).toBe(100 - 5 - 5 - (48 + 5 + 1));
    });

    it("the transcript keeps its least height at rest, and gives it up for notes at any height", async () => {
      await show();
      await viewHeight(800);
      expect(styleOf("transcript-area").minHeight).toBe(96);
      await palette();
      expect(styleOf("transcript-area").minHeight).toBe(0);
      expect(screen.getByTestId("transcript-header")).toBeTruthy();
      await act(async () => fireEvent.changeText(screen.getByTestId("composer-input"), ""));
      expect(styleOf("transcript-area").minHeight).toBe(96);
    });

    it("a low view has no header and no least transcript, with or without notes", async () => {
      await show();
      await viewHeight(TRANSCRIPT_LOW_HEIGHT - 1);
      expect(screen.queryByTestId("transcript-header")).toBeNull();
      expect(styleOf("transcript-area").minHeight).toBe(0);
      await palette();
      expect(screen.queryByTestId("transcript-header")).toBeNull();
      await viewHeight(TRANSCRIPT_LOW_HEIGHT);
      expect(screen.getByTestId("transcript-header")).toBeTruthy();
    });

    it("draws the jump button only where the transcript has room for it", async () => {
      await show();
      const area = (height: number) => act(async () => fireEvent(screen.getByTestId("transcript-area"), "layout", { nativeEvent: { layout: { x: 0, y: 0, width: 700, height } } }));
      await area(300);
      await act(async () => fireEvent.scroll(screen.getByTestId("transcript-scroll"), { nativeEvent: { contentOffset: { x: 0, y: 0 }, contentSize: { width: 700, height: 2000 }, layoutMeasurement: { width: 700, height: 300 } } }));
      expect(screen.getByTestId("transcript-jump")).toBeTruthy();
      await area(40);
      expect(screen.queryByTestId("transcript-jump")).toBeNull();
    });

    it("a low view leaves the lost connection to the app's own banner, and keeps any other trouble", async () => {
      const { mock, emit } = await show();
      await viewHeight(TRANSCRIPT_LOW_HEIGHT);
      await act(async () => mock.control.dropConnection());
      await emit({ type: "disconnected" });
      expect(screen.getByTestId("transcript-banner")).toBeTruthy();
      expect(styleOf("transcript-area").minHeight).toBe(0);
      await viewHeight(TRANSCRIPT_LOW_HEIGHT - 1);
      expect(screen.queryByTestId("transcript-banner")).toBeNull();
      await emit({ type: "refused", code: "refused" } as TranscriptEvent);
      expect(screen.getByTestId("transcript-banner")).toBeTruthy();
    });
  });

  it("changes the effort from the chip's menu", async () => {
    const { efforts } = await show("high");
    await act(async () => fireEvent.press(screen.getByTestId("effort-chip")));
    await act(async () => fireEvent.press(screen.getByText("Max")));
    expect(efforts).toEqual(["max"]);
  });

  it("shows the send hint with Ctrl", async () => {
    await show();
    expect(screen.getByTestId("composer-hint")).toHaveTextContent("Enter to send, Alt+Enter for a new line");
  });

  it("shows the send hint with Cmd on macOS", async () => {
    jest.mocked(isMac).mockReturnValue(true);
    await show();
    expect(screen.getByTestId("composer-hint")).toHaveTextContent("Enter to send, Option+Enter for a new line");
  });

  it("shows no send hint where Enter adds a line (touch-only or native)", async () => {
    jest.mocked(enterSends).mockReturnValue(false);
    await show();
    expect(screen.queryByTestId("composer-hint")).toBeNull();
  });

  it("shows the hint and the chip in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await show();
    expect(screen.getByTestId("composer-hint")).toHaveTextContent("Enter wysyła, Alt+Enter dodaje nowy wiersz");
    expect(screen.getByRole("button", { name: "Wysiłek: Domyślny" })).toBeTruthy();
  });
});
