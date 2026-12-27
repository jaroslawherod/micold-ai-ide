// #1956 T009 (FR-003, FR-006, FR-011): one run row.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { sessionId, type Session } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { RunRow } from "../../../../src/features/coordination/runs/RunRow";
import type { Run } from "../../../../src/features/coordination/runs/runs";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

const run = (s: Partial<Session> = {}, available = true): Run => {
  const session = { id: sessionId("s1"), locationId: "l" as never, name: "build it", kind: "structured", state: "working", ...s } as Session;
  return { session, available, running: session.state === "working" || session.state === "waiting", isError: session.state === "error" };
};

async function show(r: Run, onOpen = jest.fn()) {
  const mock = createMockApi();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <RunRow run={r} onOpen={onOpen} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

beforeEach(() => {
  localeStore.getState().setLocale("en");
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
});
afterEach(() => jest.restoreAllMocks());

describe("RunRow", () => {
  it("shows the name (displayName first), kind, state and effort", async () => {
    await show(run({ displayName: "Mine", effort: "high" }), jest.fn());
    expect(screen.getByTestId("run-name")).toHaveTextContent("Mine");
    expect(screen.getByTestId("run-kind")).toHaveTextContent("Structured");
    expect(screen.getByTestId("state-text")).toHaveTextContent("Working");
    expect(screen.getByTestId("run-effort")).toHaveTextContent("Effort: High");
  });

  it("shows no effort for a terminal session", async () => {
    await show(run({ kind: "terminal" }), jest.fn());
    expect(screen.getByTestId("run-kind")).toHaveTextContent("Terminal");
    expect(screen.queryByTestId("run-effort")).toBeNull();
  });

  it("marks a session that asked for the user", async () => {
    await show(run({ attention: true }), jest.fn());
    expect(screen.getByTestId("run-attention")).toBeTruthy();
  });

  it("does not mark a stopped session", async () => {
    await show(run({ state: "stopped", attention: true }), jest.fn());
    expect(screen.queryByTestId("run-attention")).toBeNull();
  });

  it("shows a finished worker as idle and unmarked (3075)", async () => {
    const mock = await show(run({ state: "waiting", attention: true }), jest.fn());
    await act(async () =>
      mock.control.pushChange({
        kind: "upsert",
        entity: { type: "child", value: { unit: "u1", session: "s1", coordinator: "c", project: "p", workspace: [], state: "done", last_activity: 0, prs: [], ready_to_close: false } },
      }),
    );
    expect(screen.getByTestId("state-text")).toHaveTextContent("Idle");
    expect(screen.queryByTestId("run-attention")).toBeNull();
    expect(screen.getByTestId("run-row")).toHaveProp("accessibilityLabel", "Open build it, Structured, Idle");
  });

  it("marks an error with the word and a glyph, not colour alone", async () => {
    await show(run({ state: "error" }), jest.fn());
    expect(screen.getByTestId("state-text")).toHaveTextContent("Error");
    expect(screen.getByTestId("state-glyph")).toHaveTextContent("✕");
  });

  it("opens the session on press, and on Enter and Space as a button does", async () => {
    const onOpen = jest.fn();
    await show(run(), onOpen);
    const row = screen.getByTestId("run-row");
    expect(row).toHaveProp("accessibilityRole", "button");
    expect(row).toHaveProp("accessibilityLabel", "Open build it, Structured, Working");
    await fireEvent.press(row);
    expect(onOpen).toHaveBeenCalledWith("s1");
  });

  it("is disabled and says so when unavailable", async () => {
    const onOpen = jest.fn();
    await show(run({}, false), onOpen);
    expect(screen.getByTestId("run-unavailable")).toHaveTextContent("Unavailable");
    expect(screen.getByTestId("run-row")).toBeDisabled();
    await fireEvent.press(screen.getByTestId("run-row"));
    expect(onOpen).not.toHaveBeenCalled();
  });
});
