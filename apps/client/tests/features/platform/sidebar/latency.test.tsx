// A state change from the feed reaches the rendered indicator within 100 ms (SC-002), and no row moves.
// No wall-clock bound (2174 T128): the indicator must show the new state as soon as the pushed change
// is flushed, with no timer run, so any debounce or delayed render fails it on every machine.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, screen, within } from "@testing-library/react-native";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";
import { expandTree } from "../../../support/sidebar";

describe("feed to indicator latency", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
  });
  afterEach(() => {
    jest.useRealTimers();
    jest.restoreAllMocks();
  });

  it("shows each change once flushed, with no timer run and every row index unchanged", async () => {
    const { mock, view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
    );
    await view;
    await act(async () => {});
    await expandTree();
    const snap = await mock.api.orchestrator.getSnapshot();
    // The tree's rows only: the attention list above it lists waiting sessions too (2174 FR-002).
    const tree = () => screen.getAllByTestId("session-row");
    const rows = () => tree().map((r) => within(r).getByText(/^session \d+$/).props.children as string);
    const before = rows();
    const target = 3;
    jest.useFakeTimers({ doNotFake: ["nextTick", "setImmediate", "queueMicrotask"] });
    for (const state of ["working", "waiting", "idle"] as const) {
      await act(async () => mock.control.pushChange({ kind: "session-state", sessionId: snap.sessions[target]!.id, state }));
      const text = within(tree()[target]!).getByTestId("state-text");
      expect(text).toHaveTextContent(state === "waiting" ? "Waiting for you" : state[0]!.toUpperCase() + state.slice(1));
      expect(rows()).toEqual(before);
      // Nothing is waiting on a timer: the change rendered on flush, not on a delayed callback.
      expect(jest.getTimerCount()).toBe(0);
    }
  });
});
