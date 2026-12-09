// 2310 T022 (US3; FR-005 to FR-010): the redesigned Picker: search, Recent, project groups with the
// daemon's name, rows with count and status, arrow keys, Enter, the pinned row, "+ New worktree…".
import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react-native";
import { PaperProvider } from "react-native-paper";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId, locationId, type Location, type Snapshot } from "@micold/protocol";
import { createTranslator } from "../../src/i18n/translator";
import { reveal } from "../../src/components/PickerRow";
import { NewSessionPicker, type NewSessionPickerProps } from "../../src/features/session/NewSessionPicker";
import { worktreeChoices } from "../../src/features/session/worktreeChoices";
import { buildTheme } from "../../src/theme/buildTheme";

const { t } = createTranslator("en");
const L3 = locationId("d1-p2-l3");
const row = (id: string) => screen.getByTestId(`new-session-row-${id}`);
const listed = () => screen.getAllByRole("radio").map((r) => String(r.props.testID).replace("new-session-row-", ""));

async function snapshot(change: (s: Snapshot) => Snapshot = (s) => s) {
  return change(await createMockApi().api.orchestrator.getSnapshot());
}
async function show(props: Partial<NewSessionPickerProps> = {}, change?: (s: Snapshot) => Snapshot) {
  const s = await snapshot(change);
  const calls = { pick: jest.fn(), submit: jest.fn(), newWorktree: jest.fn() };
  const base: NewSessionPickerProps = { t, choices: worktreeChoices(s, { kind: "connected" }), daemons: s.daemons, picked: undefined, onPick: calls.pick, onSubmit: calls.submit };
  await render(
    <PaperProvider theme={buildTheme("light")}>
      <NewSessionPicker {...base} {...props} />
    </PaperProvider>,
  );
  return calls;
}
const key = (name: string) => act(async () => fireEvent(screen.getByTestId("new-session-location-search"), "keyPress", { nativeEvent: { key: name }, preventDefault: jest.fn() }));
const status = (id: string, value: Location["status"]) => (s: Snapshot) => ({ ...s, locations: s.locations.map((l) => (l.id === id ? { ...l, status: value } : l)) });

describe("NewSessionPicker", () => {
  it("shows Recent first, then a group per project with its daemon's name, and a row's worktree, branch and sessions", async () => {
    await show({ picked: L3, preferred: L3 });
    expect(screen.getByText("Recent")).toBeTruthy();
    expect(listed()[0]).toBe("d1-p2-l3");
    expect(listed()).toHaveLength(30);
    expect(screen.getAllByText("workstation")).toHaveLength(3);
    expect(screen.getAllByText("build-box")).toHaveLength(3);
    expect(screen.getByText("project-12")).toBeTruthy();
    expect(row("d1-p2-l3")).toHaveAccessibleName(/^feature-3, branch feature\/3, \d+ sessions?$/);
    expect(row("d1-p2-l3").props.accessibilityState).toMatchObject({ checked: true, disabled: false });
    expect(row("d1-p2-l2").props.accessibilityState).toMatchObject({ checked: false });
    expect(row("d1-p1-l1")).toHaveAccessibleName(/^default worktree, branch main,/);
  });

  it("has no Recent heading with neither a selected nor an open worktree", async () => {
    await show({ picked: locationId("d1-p1-l1") });
    expect(screen.queryByText("Recent")).toBeNull();
  });

  it("picks a row on press", async () => {
    const { pick } = await show({ picked: L3 });
    await act(async () => fireEvent.press(row("d2-p1-l4")));
    expect(pick).toHaveBeenCalledWith("d2-p1-l4");
  });

  it("narrows the rows by the search box and says when none match, keeping the checked row", async () => {
    await show({ picked: L3, preferred: L3 });
    const search = screen.getByLabelText("Search locations");
    await act(async () => fireEvent.changeText(search, "feature/4"));
    expect(listed()).toHaveLength(7);
    expect(screen.queryByText("No location matches.")).toBeNull();
    await act(async () => fireEvent.changeText(search, "nothing like it"));
    expect(listed()).toEqual(["d1-p2-l3"]);
    expect(screen.getByText("No location matches.")).toBeTruthy();
  });

  it("submits on Enter in the search box", async () => {
    const { submit } = await show({ picked: L3 });
    await act(async () => fireEvent(screen.getByTestId("new-session-location-search"), "submitEditing"));
    expect(submit).toHaveBeenCalledTimes(1);
  });

  it("moves the selection with Down and Up through the rows, Recent first, and ignores other keys", async () => {
    const { pick } = await show({ picked: L3, preferred: L3 });
    await key("ArrowDown");
    expect(pick).toHaveBeenLastCalledWith("d1-p1-l1");
    await key("ArrowUp");
    expect(pick).toHaveBeenLastCalledWith("d2-p3-l5");
    await key("a");
    expect(pick).toHaveBeenCalledTimes(2);
  });

  it("does not pick when the search leaves nothing to move to, and tolerates a key event without preventDefault", async () => {
    const { pick } = await show({ picked: undefined }, status("d1-p1-l1", "missing"));
    await act(async () => fireEvent.changeText(screen.getByLabelText("Search locations"), "zzz"));
    await key("ArrowDown");
    await act(async () => fireEvent(screen.getByTestId("new-session-location-search"), "keyPress", { nativeEvent: { key: "ArrowDown" } }));
    expect(pick).not.toHaveBeenCalled();
  });

  it("lists an unusable worktree with its status, disabled and with no press effect", async () => {
    const { pick } = await show({ picked: undefined }, status("d1-p1-l2", "missing"));
    expect(row("d1-p1-l2").props.accessibilityState).toMatchObject({ disabled: true, checked: false });
    expect(row("d1-p1-l2")).toHaveAccessibleName(/, folder missing$/);
    expect(screen.getByText("folder missing")).toBeTruthy();
    await act(async () => fireEvent.press(row("d1-p1-l2")));
    expect(pick).not.toHaveBeenCalled();
  });

  it("shows a locked worktree's status on a row that can still be picked", async () => {
    await show({ picked: undefined }, status("d1-p1-l2", "locked"));
    expect(screen.getByText("locked")).toBeTruthy();
    expect(row("d1-p1-l2").props.accessibilityState).toMatchObject({ disabled: false });
  });

  it("keeps the selected worktree of an offline daemon as a pinned, unavailable row in Recent", async () => {
    const off = (s: Snapshot) => ({ ...s, daemons: s.daemons.map((d) => (d.id === daemonId("d1") ? { ...d, status: "offline" as const } : d)) });
    await show({ picked: L3, preferred: L3 }, off);
    expect(screen.getByText("Recent")).toBeTruthy();
    expect(screen.getByText("Unavailable")).toBeTruthy();
    const pinned = screen.getAllByRole("radio")[0]!;
    expect(pinned.props.accessibilityState).toMatchObject({ checked: true, disabled: true });
    expect(pinned).toHaveAccessibleName(/^feature-3, branch feature\/3, \d+ sessions?, Unavailable$/);
    expect(screen.queryByText("workstation")).toBeNull();
  });

  it("pins a deleted worktree by the word Unavailable alone", async () => {
    await show({ picked: locationId("gone-1") });
    const pinned = screen.getAllByRole("radio")[0]!;
    expect(pinned).toHaveAccessibleName("Unavailable");
    expect(screen.getAllByText("Unavailable")).toHaveLength(1);
  });

  it("says there is no usable worktree when every one is missing", async () => {
    await show({ picked: undefined }, (s) => ({ ...s, locations: s.locations.map((l) => ({ ...l, status: "missing" as const })) }));
    expect(screen.getByText(/No worktree can start a session now/)).toBeTruthy();
    expect(screen.getByLabelText("Search locations")).toBeTruthy();
  });

  it("shows the host's message and no search box when no daemon is live", async () => {
    await show({ picked: undefined, message: "No daemon is online." }, (s) => ({ ...s, daemons: s.daemons.map((d) => ({ ...d, status: "offline" as const })) }));
    expect(screen.getByText("No daemon is online.")).toBeTruthy();
    expect(screen.queryByLabelText("Search locations")).toBeNull();
    expect(screen.queryAllByRole("radio")).toHaveLength(0);
  });

  it("has a + New worktree… link that calls onNewWorktree, and none without the prop", async () => {
    const onNewWorktree = jest.fn();
    await show({ picked: L3, onNewWorktree });
    await act(async () => fireEvent.press(screen.getByTestId("new-session-new-worktree")));
    expect(onNewWorktree).toHaveBeenCalledTimes(1);
  });

  it("offers no + New worktree… link without onNewWorktree", async () => {
    await show({ picked: L3 });
    expect(screen.queryByTestId("new-session-new-worktree")).toBeNull();
  });

  it("scrolls a row into view where the platform can, and does nothing where it cannot", () => {
    const scrollIntoView = jest.fn();
    reveal({ scrollIntoView });
    expect(scrollIntoView).toHaveBeenCalledWith({ block: "nearest" });
    expect(() => [reveal({}), reveal(null)]).not.toThrow();
  });
});
