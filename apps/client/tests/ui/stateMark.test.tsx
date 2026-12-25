// #2989 research R10: the kit's state mark is a glyph and a word in a tone; StateIndicator is the
// session states' mapping onto it and keeps its output and test ids.
import React from "react";
import { AccessibilityInfo, Animated, StyleSheet } from "react-native";
import { act, screen } from "@testing-library/react-native";
import type { SessionState } from "@micold/protocol";
import { StateIndicator, StateMark, type StateTone } from "../../src/ui";
import { buildTheme } from "../../src/theme/buildTheme";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

const { colors, extraColors } = buildTheme("light");
const colourOf = (id: string) => StyleSheet.flatten(screen.getByTestId(id).props.style).color;
async function show(ui: React.ReactElement, reduced = false) {
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(reduced);
  await renderWithApi(ui).view;
  await act(async () => {});
}

beforeEach(() => localeStore.getState().setLocale("en"));
afterEach(() => jest.restoreAllMocks());

it.each<[StateTone, string]>([
  ["muted", colors.onSurfaceVariant],
  ["attention", colors.tertiary],
  ["success", extraColors.success],
  ["error", colors.error],
])("shows glyph and word in the %s tone", async (tone, colour) => {
  await show(<StateMark glyph="●" label="running" tone={tone} testID="mark" textTestID="word" />);
  expect(screen.getByTestId("mark")).toBeTruthy();
  expect(screen.getByTestId("state-glyph")).toHaveTextContent("●");
  expect(screen.getByTestId("word")).toHaveTextContent("running");
  expect([colourOf("state-glyph"), colourOf("word")]).toEqual([colour, colour]);
});

it("pulses only when asked, and not with reduced motion", async () => {
  const loop = jest.spyOn(Animated, "loop");
  await show(<StateMark glyph="●" label="running" tone="success" />);
  expect(loop).not.toHaveBeenCalled();
  await screen.unmount();
  await show(<StateMark glyph="●" label="starting" tone="muted" pulse />);
  expect(loop).toHaveBeenCalledTimes(1);
  await screen.unmount();
  loop.mockClear();
  await show(<StateMark glyph="●" label="starting" tone="muted" pulse />, true);
  expect(loop).not.toHaveBeenCalled();
});

it.each<[SessionState, string, string, string]>([
  ["working", "●", "Working", colors.onSurfaceVariant],
  ["waiting", "◆", "Waiting", colors.tertiary],
  ["idle", "○", "Idle", colors.onSurfaceVariant],
  ["error", "✕", "Error", colors.error],
  ["stopped", "■", "Stopped", colors.onSurfaceVariant],
])("keeps StateIndicator's output for %s", async (state, glyph, word, colour) => {
  await show(<StateIndicator state={state} />);
  expect(screen.getByTestId("state-indicator")).toBeTruthy();
  expect(screen.getByTestId("state-glyph")).toHaveTextContent(glyph);
  expect(screen.getByTestId("state-text")).toHaveTextContent(new RegExp(`^${word}`));
  expect(colourOf("state-text")).toBe(colour);
});
