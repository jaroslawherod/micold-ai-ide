// 2174 T024 (US8 scenarios 2-3, FR-027, FR-028): the composer sits below the transcript's scroll view,
// not in it, so it stays at the pane's bottom; a hint names the send shortcut with the platform's
// modifier. #2381 M5.4 (R-COMP-1): one box, the field above one row of controls with Send last.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { daemonId, projectId, sessionId, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { localeStore } from "../../../../src/i18n/localeStore";
import { enterSends } from "../../../../src/platform/composerKeys";
import { isMac } from "../../../../src/platform/keyboard";
import { colors, shape } from "../../../../src/theme/tokens.generated";
import { focusPrompt } from "../../../support/composer";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("../../../../src/platform/keyboard", () => {
  const mac = jest.fn(() => false);
  return { isMac: mac, modKeyLabel: () => (mac() ? "Cmd" : "Ctrl") };
});
jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

async function show(effort?: string) {
  const mock = createMockApi();
  const efforts: (string | null)[] = [];
  let emit: (e: TranscriptEvent) => void = () => undefined;
  mock.api.orchestrator.openTranscript = () => ({ close: () => undefined, onEvent: (cb) => ((emit = cb), () => undefined) });
  mock.api.orchestrator.setEffort = async (_ref, e) => void efforts.push(e);
  const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} {...(effort ? { effort } : {})} />, mock);
  await view;
  await act(async () => {});
  await act(async () => emit({ type: "opened", entries: [{ seq: 1, role: "assistant", kind: "text", text: "hello" }] }));
  await focusPrompt();
  return { efforts };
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

  it("is one box: the field, then one row of chips, quiet icon buttons and Send (R-COMP-1)", async () => {
    await show();
    const box = screen.getByTestId("composer-bar");
    expect(StyleSheet.flatten(box.props.style)).toMatchObject({ borderRadius: shape.large, backgroundColor: colors.light.surfaceContainerLow });
    expect(within(box).getByTestId("composer-input")).toBeTruthy();
    const ids = screen.getByTestId("composer-actions").queryAll((n) => /^(composer-(attach|commands|expand|send|hint)|(model|mode|effort)-chip)$/.test(String(n.props.testID))).map((n) => n.props.testID as string);
    expect([...new Set(ids)]).toEqual(["model-chip", "mode-chip", "effort-chip", "composer-attach", "composer-commands", "composer-expand", "composer-hint", "composer-send"]);
  });

  it("shows Model, Mode, Effort and Attach as the same chip, and no + menu that repeats them (R-CHIP-1)", async () => {
    await show();
    const looks = ["model-chip", "mode-chip", "effort-chip", "composer-attach"].map((id) => {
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
    const edge = () => StyleSheet.flatten(screen.getByTestId("composer-bar").props.style).borderColor;
    expect(edge()).toBe(colors.light.primary);
    await act(async () => fireEvent(screen.getByTestId("composer-input"), "blur"));
    expect(edge()).toBe(colors.light.outlineVariant);
  });

  it("names the current effort on its chip", async () => {
    await show("high");
    expect(within(screen.getByTestId("composer-actions")).getByTestId("effort-chip")).toBeTruthy();
    expect(within(screen.getByTestId("composer-bar")).getByTestId("composer-send")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Effort: High" })).toBeTruthy();
    expect(screen.queryByTestId("effort-picker")).toBeNull();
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
