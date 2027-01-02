// The waiting messages of a session (#3001 US2, US3), in the whole view: rows, edit, take back, remove,
// the hold with its release, and what a reader and a lost connection leave of them.
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { localeStore } from "../../../../src/i18n/localeStore";
import { resetDrafts } from "../../../../src/platform/drafts";
import { busy, goes, handing, interrupting, IDLE, input, refused, scriptedQueue, waits } from "../../../support/turnQueue";

const button = (name: string | RegExp) => screen.queryByRole("button", { name });
const press = (name: string | RegExp) => act(async () => fireEvent.press(screen.getByRole("button", { name })));
const disabled = (name: string | RegExp) => screen.getByRole("button", { name }).props.accessibilityState?.disabled === true;
const field = () => screen.getByTestId("queue-edit-text");
const type = (text: string) => act(async () => fireEvent.changeText(field(), text));
const composer = () => screen.getByTestId("composer-input");
const NONE = { phase: "not_running" } as const;

async function open(view: Parameters<ReturnType<typeof scriptedQueue>["opened"]>[0], role?: Parameters<typeof scriptedQueue>[0]) {
  const s = scriptedQueue(role);
  await s.show();
  await s.opened(view);
  return s;
}

describe("QueueCard", () => {
  beforeEach(() => {
    resetDrafts();
    localeStore.getState().setLocale("en");
  });

  it("lists the waiting messages in order with their text and picture names, and follows changes", async () => {
    const s = await open(input(busy(), false, waits(1, "first\nmore", "a.png", "b.png"), waits(2, "second")));
    expect(screen.getByText("2 messages wait")).toBeTruthy();
    const rows = screen.getAllByTestId("queue-row");
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent(/first.*a\.png, b\.png/);
    expect(rows[1]).toHaveTextContent(/second/);
    await s.push(input(busy(), false, waits(2, "changed")));
    expect(screen.getByText("1 message waits")).toBeTruthy();
    expect(screen.getByText("changed")).toBeTruthy();
    await s.push(input(busy()));
    expect(screen.queryByTestId("queue-card")).toBeNull();
  });

  it("edits a message's text and drops a picture", async () => {
    const s = await open(input(busy(), false, waits(1, "first", "a.png", "b.png")));
    await press("Edit message: first");
    expect(field().props.value).toBe("first");
    await type("better");
    await press("Remove a.png");
    await press("Save");
    expect(s.calls).toEqual([["editQueued", "s9", 1, { text: "better", keep: [1], pictures: 2 }]]);
    await s.pending[0]!.resolve();
    expect(screen.queryByTestId("queue-edit-text")).toBeNull();
  });

  it("cancels an edit without a request", async () => {
    const s = await open(input(busy(), false, waits(1, "first")));
    await press("Edit message: first");
    await type("x");
    await press("Cancel");
    expect(screen.queryByTestId("queue-edit-text")).toBeNull();
    expect(s.calls).toEqual([]);
  });

  it("does not save a message with nothing left or a terminal-only command, and says why", async () => {
    await open(input(busy(), false, waits(1, "first")));
    await press("Edit message: first");
    await type(" ");
    expect(disabled("Save")).toBe(true);
    expect(screen.getByText("A message needs text or a picture.")).toBeTruthy();
    await type("/login");
    expect(disabled("Save")).toBe(true);
    expect(screen.getByText(/\/login/)).toBeTruthy();
    await type("fine");
    expect(disabled("Save")).toBe(false);
  });

  it("keeps the form as typed when another window changes the message", async () => {
    const s = await open(input(busy(), false, waits(1, "first")));
    await press("Edit message: first");
    await type("mine");
    await s.push(input(busy(), false, waits(1, "theirs")));
    expect(field().props.value).toBe("mine");
    await press("Save");
    expect(s.calls).toEqual([["editQueued", "s9", 1, { text: "mine", keep: [], pictures: 0 }]]);
  });

  it("says that the edited message is gone and keeps the text until it is discarded", async () => {
    const s = await open(input(busy(), false, waits(1, "first")));
    await press("Edit message: first");
    await type("mine");
    await s.push(input(busy("none", 8)));
    expect(screen.getByText("This message was already sent or removed, so it can no longer be edited. Your text is still here.")).toBeTruthy();
    expect(field().props.value).toBe("mine");
    expect(button("Save")).toBeNull();
    await press("Discard");
    expect(screen.queryByTestId("queue-card")).toBeNull();
  });

  it.each([
    [refused("queue_gone"), /no longer be edited/],
    [refused("queue_pictures_changed"), /pictures of that message changed/],
    [refused("queue_edit_outdated"), /too old/],
    [new ApiError("timeout"), /The message was not changed\. \S/],
  ])("keeps the typed text after a refused save %#", async (error, words) => {
    const s = await open(input(busy(), false, waits(1, "first", "a.png")));
    await press("Edit message: first");
    await type("mine");
    await press("Save");
    await s.pending[0]!.reject(error);
    expect(within(screen.getByTestId("queue-edit")).getByText(words)).toBeTruthy();
    expect(field().props.value).toBe("mine");
  });

  it("takes a message back into the prompt with its pictures", async () => {
    const s = await open(input(busy(), false, waits(1, "first", "a.png")));
    await press("Take back into the prompt: first");
    expect(s.calls).toEqual([["takeQueued", "s9", 1]]);
    await s.pending[0]!.resolve({ text: "first", images: [{ name: "a.png", data: "AAAA" }] });
    expect(composer().props.value).toBe("first");
    expect(screen.getByTestId("composer-picture")).toHaveTextContent(/^a\.png/);
  });

  it("does not take a message back over a draft, and says why", async () => {
    await open(input(busy(), false, waits(1, "first")));
    await act(async () => fireEvent.changeText(composer(), "typed"));
    expect(disabled("Take back into the prompt: first")).toBe(true);
    expect(screen.getByText("To take a message back, empty the prompt first.")).toBeTruthy();
  });

  it("keeps a message whose take-back got no answer: in the queue, or in the prompt with its lost pictures named", async () => {
    const s = await open(input(busy(), false, waits(1, "first", "a.png")));
    await press("Take back into the prompt: first");
    await s.pending[0]!.reject(new ApiError("unavailable"));
    expect(composer().props.value).toBe("");
    await s.opened(input(IDLE, true, waits(1, "first", "a.png")));
    expect(composer().props.value).toBe("");
    expect(screen.getByRole("alert")).toHaveTextContent(/The message was not taken back\./);
    await press("Take back into the prompt: first");
    await s.pending[1]!.reject(new ApiError("unavailable"));
    await s.opened(input(IDLE));
    expect(composer().props.value).toBe("first");
    expect(screen.getByTestId("queue-notice")).toHaveTextContent(/It may have been sent already\. These pictures were lost: a\.png\./);
    await press("Close");
    expect(screen.queryByTestId("queue-notice")).toBeNull();
  });

  it("opens the transcript again after a take-back that timed out, and settles on that open's queue", async () => {
    const s = await open(input(busy(), false, waits(1, "first")));
    await press("Take back into the prompt: first");
    const before = s.opens();
    await s.pending[0]!.reject(new ApiError("timeout"));
    // The queue on screen may be older than the removal: it settles nothing.
    expect(screen.queryByTestId("queue-notice")).toBeNull();
    expect(composer().props.value).toBe("");
    expect(s.opens()).toBe(before + 1);
    await s.opened(input(busy()));
    expect(composer().props.value).toBe("first");
    expect(screen.getByTestId("queue-notice")).toHaveTextContent(/It may have been sent already/);
    expect(s.opens()).toBe(before + 1);
  });

  it("gives nothing of a message to one who signs in while it is taken back", async () => {
    for (const answer of ["taken", "lost", "refused"] as const) {
      const s = await open(input(busy(), false, waits(1, "first")));
      await press("Take back into the prompt: first");
      await act(async () => resetDrafts());
      if (answer === "taken") await s.pending[0]!.resolve({ text: "first", images: [] });
      else await s.pending[0]!.reject(answer === "lost" ? new ApiError("unavailable") : refused("queue_gone"));
      await s.opened(input(busy()));
      expect(composer().props.value).toBe("");
      expect(screen.queryByTestId("queue-notice")).toBeNull();
      await act(async () => screen.unmount());
    }
  });

  it("neither sends nor opens the large editor while a message is taken back", async () => {
    const s = await open(input(busy(), false, waits(1, "first")));
    const sent = jest.spyOn(s.mock.api.orchestrator, "sendPrompt");
    await press("Take back into the prompt: first");
    await act(async () => fireEvent.changeText(composer(), "typed"));
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    expect(screen.getByTestId("composer-menu-expand")).toBeDisabled();
    await act(async () => fireEvent(composer(), "keyPress", { nativeEvent: { key: "Enter", ctrlKey: true } }));
    expect(sent).not.toHaveBeenCalled();
    await s.pending[0]!.resolve({ text: "first", images: [] });
    expect(composer().props.value).toBe("typed\n\nfirst");
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    expect(screen.getByTestId("composer-menu-expand")).not.toBeDisabled();
  });

  it("removes a message after a confirmation", async () => {
    const s = await open(input(busy(), false, waits(1, "first"), waits(2, "second")));
    await press("Remove message: first");
    expect(screen.getByText("Remove this message? It will not be sent.")).toBeTruthy();
    expect(s.calls).toEqual([]);
    await act(async () => fireEvent.press(screen.getByTestId("queue-remove-confirm")));
    expect(s.calls).toEqual([["removeQueued", "s9", 1]]);
    await s.pending[0]!.resolve();
    expect(screen.queryByTestId("queue-remove")).toBeNull();
  });

  it("says that a message was already sent when a removal or a take-back is refused for it", async () => {
    const s = await open(input(busy(), false, waits(1, "first")));
    await press("Take back into the prompt: first");
    await s.pending[0]!.reject(refused("queue_gone"));
    expect(screen.getByText("That message was already sent or removed.")).toBeTruthy();
    expect(composer().props.value).toBe("");
    await press("Remove message: first");
    await act(async () => fireEvent.press(screen.getByTestId("queue-remove-confirm")));
    await s.pending[1]!.reject(refused("queue_gone"));
    expect(screen.queryByTestId("queue-remove")).toBeNull();
    expect(within(screen.getByTestId("queue-notice")).getByText("That message was already sent or removed.", { exact: false }).parent!.props.accessibilityLiveRegion).toBe("polite");
  });

  it("keeps an open edit and a take-back with their session", async () => {
    const s = scriptedQueue();
    const first = await s.show("s1");
    await s.opened(input(busy(), false, waits(1, "first"), waits(2, "second")));
    await press("Edit message: first");
    await type("mine");
    await press("Take back into the prompt: second");
    await act(async () => first.unmount());
    const other = await s.show("s2");
    await s.opened(input(busy(), false, waits(1, "first")));
    expect(screen.queryByTestId("queue-edit-text")).toBeNull();
    // Its answer comes while another session is shown: that one's prompt stays empty.
    await s.pending[0]!.resolve({ text: "second", images: [] });
    expect(composer().props.value).toBe("");
    await act(async () => other.unmount());
    await s.show("s1");
    expect(field().props.value).toBe("mine");
    expect(disabled("Save")).toBe(true);
    expect(composer().props.value).toBe("second");
    // Unknown is not gone: only the open tells.
    expect(screen.queryByText(/no longer be edited/)).toBeNull();
    await s.opened(input(busy(), false, waits(1, "first")));
    expect(disabled("Save")).toBe(false);
  });

  it("says that a held queue waits and releases it", async () => {
    const s = await open(input(busy(), false, waits(1, "first")));
    expect(button("Send queued")).toBeNull();
    expect(screen.queryByText("On hold")).toBeNull();
    await s.push(input(IDLE, true, waits(1, "first")));
    expect(screen.getByText("On hold")).toBeTruthy();
    expect(screen.getByText("The waiting messages are not sent until you press Send queued.")).toBeTruthy();
    expect(screen.getByTestId("queue-hold").props.accessibilityLiveRegion).toBe("polite");
    await press("Send queued");
    expect(s.calls).toEqual([["releaseQueue", "s9"]]);
    await s.pending[0]!.reject(new ApiError("timeout"));
    expect(screen.getByRole("alert")).toHaveTextContent(/The waiting messages were not sent\. \S/);
    expect(screen.getByText("first")).toBeTruthy();
    expect(disabled("Send queued")).toBe(false);
  });

  it("says why a queue of a stopped agent cannot be released", async () => {
    await open(input(NONE, false, waits(1, "first")));
    expect(screen.getByText("On hold")).toBeTruthy();
    expect(screen.getByText("The agent is not running, so these cannot be sent yet. Send a message to start it again.")).toBeTruthy();
    expect(button("Send queued")).toBeNull();
  });

  it("disables every control while disconnected and keeps the open edit", async () => {
    const s = await open(input(IDLE, true, waits(1, "first"), waits(2, "second")));
    await press("Edit message: second");
    await type("mine");
    await s.send({ type: "disconnected" });
    for (const name of ["Edit message: first", "Take back into the prompt: first", "Remove message: first", "Save"]) expect(disabled(name)).toBe(true);
    expect(button("Send queued") === null || disabled("Send queued")).toBe(true);
    expect(field().props.value).toBe("mine");
  });

  it("shows a reader the messages and the hold, without a control or a sentence that names one", async () => {
    const s = await open(input(IDLE, true, waits(1, "first", "a.png")), "viewer");
    expect(screen.getByTestId("queue-row")).toHaveTextContent(/first.*a\.png/);
    expect(screen.getByText("On hold")).toBeTruthy();
    expect(screen.queryByText(/Send queued/)).toBeNull();
    for (const name of [/^Edit message/, /^Take back/, /^Remove message/]) expect(button(name)).toBeNull();
    await s.push(input(NONE, true, waits(1, "first")));
    expect(screen.getByText("The agent is not running.")).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open(input(IDLE, true, waits(1, "a"), waits(2, "b")));
    expect(screen.getByText("2 wiadomości czekają")).toBeTruthy();
    expect(button("Wyślij czekające")).toBeTruthy();
  });
});

const width = (px: number) => act(async () => fireEvent(screen.getByTestId("queue-header"), "layout", { nativeEvent: { layout: { x: 0, y: 0, width: px, height: 40 } } }));
const call = { seq: 1, kind: "tool_call", role: "assistant", text: 'Bash {"command":"make"}', tool_use_id: "t1" } as const;
const COMMAND = "The worker receives this when its current command finishes.";
const PAUSE = "The worker receives this at its next pause.";

describe("QueueCard: Send now (#3218)", () => {
  beforeEach(() => {
    resetDrafts();
    localeStore.getState().setLocale("en");
  });

  it("sends one waiting message now and shows it apart from the ones that wait", async () => {
    const s = await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second"))));
    await press("Send now: second");
    expect(s.calls).toEqual([["sendNow", "s9", [2]]]);
    // Its own controls wait for the answer; those of the others do not.
    for (const name of ["Send now: second", "Edit message: second", "Take back into the prompt: second", "Remove message: second"]) expect(disabled(name)).toBe(true);
    for (const name of ["Send now: first", "Edit message: first", "Remove message: first"]) expect(disabled(name)).toBe(false);
    await s.push(handing(input(busy(), false, waits(1, "first")), goes(2, "second", "next_pause", "a.png")));
    await s.pending[0]!.resolve();
    expect(screen.getByText("1 message waits")).toBeTruthy();
    expect(screen.getAllByTestId("queue-row")).toHaveLength(1);
    const row = screen.getByTestId("handed-row");
    expect(row).toHaveTextContent(/second.*a\.png/);
    expect(within(row).queryAllByRole("button")).toHaveLength(0);
    expect(within(screen.getByTestId("handed-says")).getByText(PAUSE)).toBeTruthy();
    expect(screen.getByTestId("handed-says").props.accessibilityLiveRegion).toBe("polite");
    expect(screen.getByTestId("queue-divider")).toBeTruthy();
    await s.push(handing(input(busy(), false, waits(1, "first"))));
    expect(screen.queryByTestId("handed-row")).toBeNull();
    expect(screen.queryByTestId("queue-divider")).toBeNull();
  });

  it("does not put a message back that was sent now while its take-back got no answer", async () => {
    const s = await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second"))));
    await press("Take back into the prompt: first");
    // Not from here: it is on its way to the prompt.
    expect(disabled("Send now: first")).toBe(true);
    expect(disabled("Send now: second")).toBe(false);
    await press("Send all now");
    expect(s.calls.at(-1)).toEqual(["sendNow", "s9", [2]]);
    await s.pending[1]!.resolve();
    await s.pending[0]!.reject(new ApiError("timeout"));
    await s.opened(handing(input(busy(), false, waits(2, "second")), goes(1, "first")));
    expect(screen.getByTestId("queue-notice")).toHaveTextContent(/That message was already sent or removed\./);
    expect(composer().props.value).toBe("");
  });

  it("says that the message is received after the command that runs, and follows it", async () => {
    const s = scriptedQueue();
    await s.show();
    await s.opened(handing(input(busy()), goes(1, "a"), goes(2, "b")), { entries: [call] });
    // Once above both.
    expect(screen.getAllByText(COMMAND)).toHaveLength(1);
    await s.send({ type: "entries", entries: [{ ...call, seq: 2, kind: "tool_result", text: "ok" }] });
    expect(screen.getByText(PAUSE)).toBeTruthy();
    await s.push(handing(input(busy("asked")), goes(1, "a"), goes(2, "/c", "turn_end")));
    expect(screen.getAllByText("The worker receives this next.")).toHaveLength(1);
  });

  it("does not take a call that waits for an answer for a command that runs", async () => {
    const s = scriptedQueue();
    await s.show();
    await s.opened(handing(input(busy()), goes(1, "a")), { entries: [call] });
    await s.send({ type: "permission_requested", prompt: { id: 1, tool_use_id: "t1", tool: "Bash", ask: { kind: "tool" }, input_preview: "make", choices: [] } } as never);
    expect(screen.getByText(PAUSE)).toBeTruthy();
  });

  it("keeps a slash command for the time between turns, and says why", async () => {
    const s = await open(handing(input(busy(), false, { ...waits(1, "/compact"), between_turns: true })));
    expect(button(/^Send now/)).toBeNull();
    expect(screen.getByText("This command can only be sent between turns.")).toBeTruthy();
    expect(button("Edit message: /compact")).toBeTruthy();
    await s.push(handing(input(IDLE, true, { ...waits(1, "/compact"), between_turns: true })));
    expect(button("Send now: /compact")).toBeTruthy();
    expect(screen.queryByText("This command can only be sent between turns.")).toBeNull();
  });

  it.each([
    [refused("queue_gone"), "That message was already sent or removed."],
    [refused("needs_turn_end"), "The worker can take this command only between turns."],
    [refused("session_held"), "The session is kept from working right now. The message keeps waiting."],
    [refused("send_now_outdated"), "This daemon is too old for this. Update it."],
  ])("says why nothing was sent, and keeps the message %#", async (error, words) => {
    const s = await open(handing(input(busy(), false, waits(1, "first"))));
    await press("Send now: first");
    await s.pending[0]!.reject(error);
    expect(screen.getByTestId("queue-notice")).toHaveTextContent(new RegExp(words.replace(/\./g, "\\.")));
    expect(screen.getByTestId("queue-row")).toHaveTextContent(/first/);
    expect(disabled("Send now: first")).toBe(false);
    await press("Send now: first");
    expect(screen.queryByTestId("queue-notice")).toBeNull();
  });

  it("puts edit, take back and remove in a menu on a narrow card, and back on a wide one", async () => {
    const s = await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second"))));
    await width(374);
    expect(button("Send now: first")).toBeTruthy();
    for (const name of [/^Edit message/, /^Take back/, /^Remove message/]) expect(button(name)).toBeNull();
    await press("More actions: first");
    await act(async () => fireEvent.press(screen.getByTestId("queue-take-back")));
    expect(s.calls).toEqual([["takeQueued", "s9", 1]]);
    await press("More actions: second");
    expect(screen.getByText("Another message is being taken back.")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("queue-edit-open")));
    expect(field().props.value).toBe("second");
    await press("Cancel");
    await width(700);
    expect(button("Edit message: first")).toBeTruthy();
    expect(button(/^More actions: first/)).toBeNull();
  });

  it("removes from the menu of a narrow card, which says why the edit is not possible", async () => {
    await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second"))));
    await width(374);
    await press("More actions: second");
    await act(async () => fireEvent.press(screen.getByTestId("queue-edit-open")));
    await press("More actions: first");
    expect(screen.getAllByText("Save or cancel the open edit first.").length).toBeGreaterThan(0);
    await act(async () => fireEvent.press(screen.getByTestId("queue-remove-open")));
    expect(screen.getByText("Remove this message? It will not be sent.")).toBeTruthy();
  });

  it("disables Send now, Send all now and the menu while disconnected", async () => {
    const s = await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second")), goes(3, "third")));
    await s.send({ type: "disconnected" });
    expect(disabled("Send now: first")).toBe(true);
    expect(disabled("Send all now")).toBe(true);
    expect(screen.getByTestId("handed-row")).toHaveTextContent(/third/);
    await width(374);
    expect(disabled("More actions: first")).toBe(true);
  });

  it("offers neither to a reader, who sees both groups and all sentences", async () => {
    await open(handing(input(busy(), false, { ...waits(1, "/compact"), between_turns: true }, { ...waits(2, "b"), unsure: true }), goes(3, "third")), "viewer");
    expect(button(/^Send/)).toBeNull();
    expect(screen.getByText(PAUSE)).toBeTruthy();
    expect(screen.getByText("This command can only be sent between turns.")).toBeTruthy();
    expect(screen.getByText("The worker may not have received this message.")).toBeTruthy();
  });

  it("offers neither for a daemon that does not know it", async () => {
    await open(input(busy(), false, waits(1, "first"), waits(2, "second")));
    expect(button(/^Send (now|all)/)).toBeNull();
  });

  it("shows no Send now on the message that is edited", async () => {
    await open(handing(input(busy(), false, waits(1, "first"))));
    await press("Edit message: first");
    expect(button(/^Send now/)).toBeNull();
  });
});

describe("QueueCard: Send all now (#3218)", () => {
  beforeEach(() => {
    resetDrafts();
    localeStore.getState().setLocale("en");
  });

  it("sends every waiting message now, with a turn open and two or more waiting", async () => {
    const s = await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second"))));
    await press("Send all now");
    expect(s.calls).toEqual([["sendNow", "s9", [1, 2]]]);
    expect(disabled("Send all now")).toBe(true);
    await s.push(handing(input(busy()), goes(1, "first"), goes(2, "second")));
    await s.pending[0]!.resolve();
    expect(screen.getByText("2 messages on their way")).toBeTruthy();
    expect(screen.queryByText("On hold")).toBeNull();
    expect(button("Send all now")).toBeNull();
    await s.push(handing(input(busy(), false, waits(3, "third")), goes(1, "first"), goes(2, "second")));
    expect(screen.getByText("1 message waits")).toBeTruthy();
    expect(button("Send all now")).toBeNull();
    await s.push(handing(input(busy())));
    expect(screen.queryByTestId("queue-card")).toBeNull();
  });

  it("is not there without a turn, where Send queued releases the queue", async () => {
    await open(handing(input(IDLE, true, waits(1, "first"), waits(2, "second"))));
    expect(button("Send all now")).toBeNull();
    expect(button("Send queued")).toBeTruthy();
  });

  it("is tonal alone, and a text button beside Send queued", async () => {
    const s = await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second"))));
    const fill = () => StyleSheet.flatten(screen.getByTestId("queue-send-all").props.style).backgroundColor;
    expect(fill()).not.toBe("transparent");
    await s.push(handing(input(busy(), true, waits(1, "first"), waits(2, "second"))));
    expect(button("Send queued")).toBeTruthy();
    expect(fill()).toBe("transparent");
  });

  it("waits for an open edit, and says so", async () => {
    await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second"))));
    await press("Edit message: first");
    expect(disabled("Send all now")).toBe(true);
    expect(screen.getByText("Save or cancel the open edit first.")).toBeTruthy();
    await press("Cancel");
    expect(disabled("Send all now")).toBe(false);
    expect(screen.queryByText("Save or cancel the open edit first.")).toBeNull();
  });

  it("says why when it is refused, and can be pressed again", async () => {
    const s = await open(handing(input(busy(), false, waits(1, "first"), waits(2, "second"))));
    await press("Send all now");
    await s.pending[0]!.reject(refused("session_held"));
    expect(screen.getByTestId("queue-notice")).toHaveTextContent(/kept from working/);
    expect(disabled("Send all now")).toBe(false);
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open(handing(input(busy(), false, waits(1, "a"), waits(2, "b")), goes(3, "c")));
    expect(button("Wyślij wszystkie teraz")).toBeTruthy();
    expect(button("Wyślij teraz: a")).toBeTruthy();
    expect(screen.getByText("Agent otrzyma to przy najbliższej przerwie.")).toBeTruthy();
  });
});

describe("QueueCard: a message that may not have been received (#3218)", () => {
  beforeEach(() => {
    resetDrafts();
    localeStore.getState().setLocale("en");
  });

  it("says so with an icon and in words, and offers all that a waiting message has", async () => {
    await open(handing(input(IDLE, true, { ...waits(1, "first"), unsure: true }, waits(2, "second"))));
    const rows = screen.getAllByTestId("queue-row");
    expect(within(rows[0]!).getByText("The worker may not have received this message.")).toBeTruthy();
    expect(within(rows[0]!).getByTestId("queue-unsure", { includeHiddenElements: true })).toBeTruthy();
    expect(within(rows[1]!).queryByText("The worker may not have received this message.")).toBeNull();
    for (const name of ["Send now: first", "Edit message: first", "Take back into the prompt: first", "Remove message: first"]) expect(disabled(name)).toBe(false);
    expect(screen.getByText("The waiting messages are not sent until you press Send queued.")).toBeTruthy();
  });

  it("offers no Send now while the agent does not run", async () => {
    await open(handing(input(NONE, true, { ...waits(1, "first"), unsure: true })));
    expect(button(/^Send now/)).toBeNull();
    expect(button("Edit message: first")).toBeTruthy();
  });
});

describe("QueueCard: Interrupt and send now (#3218)", () => {
  beforeEach(() => {
    resetDrafts();
    localeStore.getState().setLocale("en");
  });

  const WARNING = "The command or subagent that runs now is cancelled, and its unfinished work may be lost.";
  const WITHDRAWN = "The request that waits for your answer is withdrawn.";
  const item = () => screen.queryByTestId("queue-interrupt");
  const choose = async (name: string) => {
    await press(`More actions: ${name}`);
    await act(async () => fireEvent.press(screen.getByTestId("queue-interrupt")));
  };
  const answer = (which: "confirm" | "cancel") => act(async () => fireEvent.press(screen.getByTestId(`queue-interrupt-dialog-${which}`)));

  it("warns first, sends nothing when cancelled, and names the turn and the message when confirmed", async () => {
    const s = await open(interrupting(input(busy(), false, waits(1, "first"))));
    await choose("first");
    expect(screen.getByTestId("queue-interrupt-dialog-body")).toHaveTextContent(WARNING);
    await answer("cancel");
    expect(screen.queryByTestId("queue-interrupt-dialog")).toBeNull();
    expect(s.calls).toEqual([]);
    await choose("first");
    await answer("confirm");
    expect(s.calls).toEqual([["interruptAndSend", "s9", 7, 1]]);
    expect(disabled("Send now: first")).toBe(true);
    expect(disabled("More actions: first")).toBe(true);
    await s.pending[0]!.resolve();
    expect(screen.queryByTestId("queue-interrupt-dialog")).toBeNull();
    expect(screen.queryByTestId("queue-notice")).toBeNull();
  });

  it("cannot be chosen for a message that is being taken back", async () => {
    await open(interrupting(input(busy(), false, waits(1, "first"))));
    await press("Take back into the prompt: first");
    await press("More actions: first");
    expect(screen.getByTestId("queue-interrupt").props.accessibilityState?.disabled).toBe(true);
  });

  it("is in the menu of a handed-over message", async () => {
    const s = await open(interrupting(input(busy()), goes(1, "first")));
    await choose("first");
    await answer("confirm");
    expect(s.calls).toEqual([["interruptAndSend", "s9", 7, 1]]);
  });

  it("comes last in the menu of a narrow card", async () => {
    const s = await open(interrupting(input(busy(), false, waits(1, "first"))));
    await width(374);
    await choose("first");
    await answer("confirm");
    expect(s.calls).toEqual([["interruptAndSend", "s9", 7, 1]]);
  });

  it("names the turn that was open when the dialog opened", async () => {
    const s = await open(interrupting(input(busy(), false, waits(1, "first"))));
    await choose("first");
    await s.push(interrupting(input(busy("none", 8), false, waits(1, "first"))));
    await answer("confirm");
    expect(s.calls).toEqual([["interruptAndSend", "s9", 7, 1]]);
  });

  it("says that the turn had already ended, also when nothing is left in the card", async () => {
    const s = await open(interrupting(input(busy(), false, waits(1, "first"))));
    await choose("first");
    await s.push(interrupting(input(IDLE)));
    await answer("confirm");
    await s.pending[0]!.reject(refused("turn_ended"));
    expect(screen.queryByTestId("queue-interrupt-dialog")).toBeNull();
    expect(screen.queryByTestId("queue-card")).toBeNull();
    expect(screen.getByTestId("queue-notice")).toHaveTextContent(/The turn had already ended\. Nothing was interrupted\./);
  });

  it("says that a request which waits for an answer is withdrawn", async () => {
    const s = await open(interrupting(input(busy(), false, waits(1, "first"))));
    await s.send({ type: "permission_requested", prompt: { id: 1, tool_use_id: "t1", tool: "Bash", ask: { kind: "tool" }, input_preview: "make", choices: [] } } as never);
    await choose("first");
    expect(screen.getByTestId("queue-interrupt-dialog-body")).toHaveTextContent(`${WARNING} ${WITHDRAWN}`);
  });

  it.each([
    ["a daemon that does not know it", handing(input(busy(), false, waits(1, "first")), goes(2, "second"))],
    ["no turn", interrupting(input(IDLE, true, waits(1, "first")))],
  ])("is not there with %s, and a wide card then has no menu", async (_, view) => {
    await open(view);
    expect(button(/^More actions/)).toBeNull();
    await width(374);
    const more = button("More actions: first");
    await act(async () => fireEvent.press(more!));
    expect(item()).toBeNull();
  });

  it("is not there for a reader", async () => {
    await open(interrupting(input(busy(), false, waits(1, "first")), goes(2, "second")), "viewer");
    expect(button(/^More actions/)).toBeNull();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open(interrupting(input(busy(), false, waits(1, "a"))));
    await press("Więcej działań: a");
    await act(async () => fireEvent.press(screen.getByText("Przerwij i wyślij teraz")));
    expect(screen.getByTestId("queue-interrupt-dialog-body")).toHaveTextContent("Trwające polecenie lub podagent zostanie anulowane, a niedokończona praca może przepaść.");
  });
});
