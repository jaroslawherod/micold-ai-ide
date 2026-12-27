// The turn strip (#3001 US1): Stop while a turn is in progress, "Stopping…" from the press, the overdue
// notice with its two ways on, failures in words, and what a reader and a lost connection leave of it.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type ContentEntry } from "@micold/protocol";
import { localeStore } from "../../../../src/i18n/localeStore";
import { resetDrafts } from "../../../../src/platform/drafts";
import { busy, IDLE, input, refused, scriptedQueue } from "../../../support/turnQueue";

const press = (name: string) => act(async () => fireEvent.press(screen.getByRole("button", { name })));
const button = (name: string) => screen.queryByRole("button", { name });
const disabled = (name: string) => screen.getByRole("button", { name }).props.accessibilityState?.disabled === true;

describe("TurnStrip", () => {
  beforeEach(() => {
    resetDrafts();
    localeStore.getState().setLocale("en");
  });

  it("offers Stop only while a turn is in progress", async () => {
    const s = scriptedQueue();
    await s.show();
    expect(button("Stop")).toBeNull();
    await s.opened(input(IDLE));
    expect(button("Stop")).toBeNull();
    await s.push(input(busy()));
    expect(button("Stop")).toBeTruthy();
    await s.push(input({ phase: "not_running" }));
    expect(button("Stop")).toBeNull();
  });

  it("says Stopping… from the press until the turn ends, and stops the turn it showed", async () => {
    const s = scriptedQueue();
    await s.show();
    await s.opened(input(busy("none", 41)));
    await press("Stop");
    expect(s.calls).toEqual([["stopTurn", "s9", 41]]);
    expect(screen.getByTestId("turn-stopping")).toHaveTextContent("Stopping…");
    expect(screen.getByTestId("turn-stopping").props.accessibilityLiveRegion).toBe("polite");
    expect(button("Stop")).toBeNull();
    await s.pending[0]!.resolve();
    expect(screen.getByTestId("turn-stopping")).toBeTruthy();
    await s.push(input(IDLE));
    expect(screen.queryByTestId("turn-stopping")).toBeNull();
    // The next turn starts clean.
    await s.push(input(busy("none", 42)));
    expect(button("Stop")).toBeTruthy();
  });

  it("says Stopping… for a stop another window asked for", async () => {
    const s = scriptedQueue();
    await s.show();
    await s.opened(input(busy("asked")));
    expect(screen.getByText("Stopping…")).toBeTruthy();
    expect(button("Stop")).toBeNull();
  });

  it("offers to stop again or to stop the session when a stop is overdue, and clears when the turn ends", async () => {
    const s = scriptedQueue();
    await s.show();
    await s.opened(input(busy("overdue")));
    expect(screen.getByText("The turn has not stopped yet.")).toBeTruthy();
    expect(screen.getByText("The conversation and the waiting messages are kept; your next message starts the agent again.")).toBeTruthy();
    expect(screen.getByTestId("turn-overdue-text").props.accessibilityLiveRegion).toBe("polite");
    await press("Stop again");
    await s.pending[0]!.resolve();
    await press("Stop the session");
    await s.pending[1]!.resolve();
    expect(s.calls).toEqual([["stopTurn", "s9", 7], ["stopSession", "s9"]]);
    await s.push(input({ phase: "not_running" }, true));
    expect(screen.queryByText("The turn has not stopped yet.")).toBeNull();
  });

  it("offers only to stop a coordinator's turn again: its session would be replaced", async () => {
    const s = scriptedQueue("owner", { coordinator: true });
    await s.show();
    await s.opened(input(busy("overdue")));
    expect(button("Stop again")).toBeTruthy();
    expect(button("Stop the session")).toBeNull();
    expect(screen.queryByText(/your next message starts the agent again/)).toBeNull();
  });

  it("reports a stop that failed and offers it again", async () => {
    const s = scriptedQueue();
    await s.show();
    await s.opened(input(busy()));
    await press("Stop");
    await s.pending[0]!.reject(new ApiError("timeout"));
    expect(screen.getByRole("alert")).toHaveTextContent(/The turn was not stopped\. \S/);
    expect(button("Stop")).toBeTruthy();
    await s.push(input(busy("overdue")));
    await press("Stop the session");
    await s.pending[1]!.reject(refused("not_found"));
    expect(screen.getByRole("alert")).toHaveTextContent(/The turn was not stopped\. \S/);
    await s.push(input(IDLE));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("is disabled while the connection is lost or the transcript is not live", async () => {
    const s = scriptedQueue();
    await s.show();
    await s.opened(input(busy()));
    expect(disabled("Stop")).toBe(false);
    await s.send({ type: "disconnected" });
    expect(disabled("Stop")).toBe(true);
    await press("Stop");
    expect(s.calls).toEqual([]);
  });

  it("gives a reader the words and no control", async () => {
    const s = scriptedQueue("viewer");
    await s.show();
    await s.opened(input(busy()));
    expect(button("Stop")).toBeNull();
    await s.push(input(busy("asked")));
    expect(screen.getByText("Stopping…")).toBeTruthy();
    await s.push(input(busy("overdue")));
    expect(screen.getByText("The turn has not stopped yet.")).toBeTruthy();
    expect(button("Stop again")).toBeNull();
    expect(button("Stop the session")).toBeNull();
    expect(screen.queryByText(/your next message/)).toBeNull();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    const s = scriptedQueue();
    await s.show();
    await s.opened(input(busy()));
    await press("Zatrzymaj");
    expect(screen.getByText("Zatrzymywanie…")).toBeTruthy();
  });

  it("marks a turn that was stopped, in place of the line of an agent that exited", async () => {
    const ended: ContentEntry = { seq: 1, role: "system", kind: "status", text: "", turn_end: true, interrupted: true, cli_exited: true };
    const s = scriptedQueue();
    const shown = await s.show();
    await s.opened(input(IDLE), { entries: [ended] });
    expect(screen.getByTestId("transcript-interrupted")).toHaveTextContent("The turn was stopped before it finished.");
    expect(screen.queryByTestId("transcript-cli-exited")).toBeNull();
    await act(async () => shown.unmount());
    // A reload reads the same history.
    await s.show();
    await s.opened(input(IDLE), { entries: [ended] });
    expect(screen.getByTestId("transcript-interrupted")).toBeTruthy();
  });
});
