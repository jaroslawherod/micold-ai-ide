// 2174 T024 (US8 scenarios 2-3, FR-027, FR-028): the composer sits below the transcript's scroll view,
// not in it, so it stays at the pane's bottom; the effort chip sits beside Send; a hint names the
// send shortcut with the platform's modifier.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { daemonId, projectId, sessionId, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../src/features/transcript/TranscriptView";
import { localeStore } from "../../src/i18n/localeStore";
import { enterSends } from "../../src/platform/composerKeys";
import { isMac } from "../../src/platform/keyboard";
import { focusPrompt } from "../support/composerMenu";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("../../src/platform/keyboard", () => {
  const mac = jest.fn(() => false);
  return { isMac: mac, modKeyLabel: () => (mac() ? "Cmd" : "Ctrl") };
});
jest.mock("../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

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

  it("keeps the in-pill icon buttons compact and the pill's controls inside it (#2340)", async () => {
    await show();
    const pill = screen.getByTestId("composer-pill");
    for (const id of ["composer-attach", "composer-commands", "composer-expand"]) {
      // The testID lands on the inner pressable: the sized wrapper is an ancestor.
      let node = within(pill).getByTestId(id) as { props: { style?: unknown }; parent: unknown };
      while (StyleSheet.flatten(node.props.style as never)?.width === undefined && node.parent) node = node.parent as typeof node;
      const style = StyleSheet.flatten(node.props.style as never);
      expect(style.width).toBeLessThanOrEqual(36);
      expect(style.height).toBeLessThanOrEqual(36);
    }
    const pillStyle = StyleSheet.flatten(pill.props.style);
    expect(pillStyle.alignItems).toBe("center");
    expect(pillStyle.paddingEnd).toBeGreaterThan(0);
    expect(pillStyle.minHeight).toBeGreaterThanOrEqual(48);
  });

  it("shows the model, effort and mode chips in that order under the bar with no menu opened (#2344 US2-1, FR-002)", async () => {
    await show();
    const row = screen.getByTestId("composer-actions");
    const ids = ["model-chip", "effort-chip", "mode-chip"];
    const slots = row.children.slice(0, 3).map((c) => (typeof c === "string" ? null : ids.find((id) => within(c).queryByTestId(id)) ?? null));
    expect(slots).toEqual(ids);
  });

  it("lists only attach, slash commands and expand in the + menu (#2344 US2-3, FR-008)", async () => {
    await show();
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    for (const id of ["composer-menu-attach", "composer-menu-commands", "composer-menu-expand"]) expect(screen.getByTestId(id)).toBeTruthy();
    expect(screen.queryByTestId("composer-menu-mode")).toBeNull();
    expect(screen.queryByTestId("composer-menu-effort")).toBeNull();
  });

  it("shows the effort chip, naming the current level", async () => {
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
