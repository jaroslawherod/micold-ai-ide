// #2061 T024: ending a session asks first: confirm ends it, cancel keeps it; en and pl.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, daemonId, sessionId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { EndSessionDialog } from "../../../src/features/sessions/EndSessionDialog";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

async function open(mock = createMockApi()) {
  const ended = jest.fn();
  const dismissed = jest.fn();
  const calls: unknown[] = [];
  mock.api.orchestrator.endSession = async (ref) => {
    calls.push(ref);
  };
  const { view } = renderWithApi(
    <EndSessionDialog visible daemon={daemonId("d1")} session={sessionId("s9")} name="build" onDismiss={dismissed} onEnded={ended} />,
    mock,
  );
  await view;
  return { mock, ended, dismissed, calls };
}

describe("EndSessionDialog", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("ends the session on confirm", async () => {
    const { ended, calls } = await open();
    expect(screen.getByText("End “build”? Its process stops and the session is removed.")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "End session" })));
    expect(calls).toEqual([{ daemon: "d1", session: "s9" }]);
    expect(ended).toHaveBeenCalled();
  });

  it("keeps the session on cancel", async () => {
    const { ended, dismissed, calls } = await open();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Cancel" })));
    expect(calls).toEqual([]);
    expect(ended).not.toHaveBeenCalled();
    expect(dismissed).toHaveBeenCalled();
  });

  it("shows a refusal translated", async () => {
    const mock = createMockApi();
    const { ended } = await open(mock);
    mock.api.orchestrator.endSession = () => Promise.reject(new ApiError("refused", "busy"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "End session" })));
    expect(screen.getByRole("alert")).toHaveTextContent("The daemon is busy. Try again in a moment.");
    expect(ended).not.toHaveBeenCalled();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    expect(screen.getByRole("button", { name: "Zakończ sesję" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Anuluj" })).toBeTruthy();
  });
});
