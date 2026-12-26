// The waiting messages of a session (#3001 US2, US3), in the whole view: rows, edit, take back, remove,
// the hold with its release, and what a reader and a lost connection leave of them.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { localeStore } from "../../../../src/i18n/localeStore";
import { resetDrafts } from "../../../../src/platform/drafts";
import { busy, IDLE, input, refused, scriptedQueue, waits } from "../../../support/turnQueue";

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
    expect(disabled("Large editor")).toBe(true);
    await act(async () => fireEvent(composer(), "keyPress", { nativeEvent: { key: "Enter", ctrlKey: true } }));
    expect(sent).not.toHaveBeenCalled();
    await s.pending[0]!.resolve({ text: "first", images: [] });
    expect(composer().props.value).toBe("typed\n\nfirst");
    expect(disabled("Large editor")).toBe(false);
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
    expect(screen.getByTestId("queue-notice").props.accessibilityLiveRegion).toBe("polite");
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
    expect(screen.getByText("None of these is sent until you press Send queued.")).toBeTruthy();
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
