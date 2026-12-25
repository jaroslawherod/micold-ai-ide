// The permission card on its own: a question prompt's selection rules (single vs multi select),
// when Answer unlocks, what it sends, the disabled and resolved states, and the failure alert.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, daemonId, sessionId, type PermissionChoice, type PermissionPrompt, type PermissionResolution } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { PermissionCard } from "../../../../src/features/sessions/transcript/PermissionCard";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

const opt = (label: string, description = "") => ({ label, description });
const question = (...qs: { header: string; text: string; multi_select: boolean; options: { label: string; description: string }[] }[]): PermissionPrompt => ({
  id: 5,
  tool_name: "AskUserQuestion",
  input_preview: '{"questions":[]}',
  ask: { kind: "question", questions: qs },
});
const single = { header: "Db", text: "Which database?", multi_select: false, options: [opt("pg", "Postgres"), opt("sqlite")] };
const multi = { header: "Keep running", text: "Which to keep?", multi_select: true, options: [opt("a"), opt("b"), opt("c")] };

async function mount(prompt: PermissionPrompt, props: { enabled?: boolean; resolution?: PermissionResolution | null; reject?: boolean } = {}) {
  const mock = createMockApi();
  const answers: PermissionChoice[] = [];
  mock.api.orchestrator.answerPermission = async (_ref, _id, choice) => {
    if (props.reject) throw new ApiError("refused", "not_found");
    answers.push(choice);
  };
  const { view } = renderWithApi(<PermissionCard daemon={daemonId("d1")} sessionId={sessionId("s1")} held={{ prompt, resolution: props.resolution ?? null }} enabled={props.enabled ?? true} />, mock);
  await view;
  await act(async () => {});
  return answers;
}
const press = (node: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(node));
const answerButton = () => screen.getByRole("button", { name: "Answer" });
const isDisabled = (n: ReturnType<typeof answerButton>) => n.props.accessibilityState?.disabled === true;

describe("PermissionCard question prompt", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the header, the question text and every option with its description", async () => {
    await mount(question(single));
    expect(screen.getByText("Db")).toBeTruthy();
    expect(screen.getByText("Which database?")).toBeTruthy();
    expect(screen.getByLabelText("pg: Postgres")).toBeTruthy();
    expect(screen.getByLabelText("sqlite")).toBeTruthy();
    expect(screen.getByTestId("permission-attention")).toBeTruthy();
  });

  it("keeps Answer disabled until each question has a choice", async () => {
    const answers = await mount(question(single, multi));
    await press(screen.getByLabelText("sqlite"));
    expect(isDisabled(answerButton())).toBe(true);
    await press(answerButton());
    expect(answers).toEqual([]);
    await press(screen.getByLabelText("a"));
    expect(isDisabled(answerButton())).toBe(false);
  });

  it("replaces the choice on a single-select question", async () => {
    const answers = await mount(question(single));
    await press(screen.getByLabelText("pg: Postgres"));
    await press(screen.getByLabelText("sqlite"));
    await press(answerButton());
    expect(answers).toEqual([{ kind: "answer", answers: [{ labels: ["sqlite"] }] }]);
  });

  it("adds and removes choices on a multi-select question, in the order picked", async () => {
    const answers = await mount(question(multi));
    await press(screen.getByLabelText("c"));
    await press(screen.getByLabelText("a"));
    await press(screen.getByLabelText("b"));
    await press(screen.getByLabelText("a"));
    await press(answerButton());
    expect(answers).toEqual([{ kind: "answer", answers: [{ labels: ["c", "b"] }] }]);
  });

  it("unlocks Answer again after the last choice is deselected, then locks it", async () => {
    await mount(question(multi));
    await press(screen.getByLabelText("a"));
    await press(screen.getByLabelText("a"));
    expect(isDisabled(answerButton())).toBe(true);
  });

  it("sends one answer per question, each with its own labels", async () => {
    const answers = await mount(question(single, multi));
    await press(screen.getByLabelText("pg: Postgres"));
    await press(screen.getByLabelText("a"));
    await press(screen.getByLabelText("c"));
    await press(answerButton());
    expect(answers).toEqual([{ kind: "answer", answers: [{ labels: ["pg"] }, { labels: ["a", "c"] }] }]);
  });

  it("declines the question without choosing", async () => {
    const answers = await mount(question(single));
    await press(screen.getByRole("button", { name: "Decline" }));
    expect(answers).toEqual([{ kind: "decline_question" }]);
  });

  it("answers once: a second press is ignored after delivery", async () => {
    const answers = await mount(question(single));
    await press(screen.getByLabelText("sqlite"));
    await press(answerButton());
    await press(answerButton());
    expect(answers).toHaveLength(1);
    expect(isDisabled(answerButton())).toBe(true);
  });

  it("offers nothing while disconnected", async () => {
    const answers = await mount(question(single), { enabled: false });
    await press(screen.getByLabelText("sqlite"));
    await press(screen.getByRole("button", { name: "Decline" }));
    expect(answers).toEqual([]);
    expect(isDisabled(answerButton())).toBe(true);
  });

  it("shows how it ended and no options once resolved", async () => {
    await mount(question(single), { resolution: "answered" });
    expect(screen.getByTestId("permission-resolution")).toBeTruthy();
    expect(screen.queryByLabelText("sqlite")).toBeNull();
    expect(screen.queryByRole("button", { name: "Answer" })).toBeNull();
    expect(screen.queryByTestId("permission-attention")).toBeNull();
  });

  it("alerts when delivery is refused and lets the user try again", async () => {
    await mount(question(single), { reject: true });
    await press(screen.getByLabelText("sqlite"));
    await press(answerButton());
    expect(screen.getByRole("alert")).toHaveTextContent(/The answer was not delivered\. \S/);
    expect(isDisabled(answerButton())).toBe(false);
  });
});

// #3001 US4: a cut input is read whole before the answer, and nothing the card holds is lost by it.
describe("PermissionCard with a cut input", () => {
  const cut: PermissionPrompt = { id: 5, tool_name: "Bash", input_preview: '{"command":"long', input_truncated: true, ask: { kind: "tool" } };
  const WHOLE = '{"command":"long and whole"}';
  beforeEach(() => localeStore.getState().setLocale("en"));

  async function mountCut(prompt: PermissionPrompt = cut, props: { enabled?: boolean; resolution?: PermissionResolution | null; role?: "owner" | "viewer" } = {}) {
    const mock = createMockApi();
    mock.control.setRole(props.role ?? "owner");
    const reads: { id: number; resolve(text: string): Promise<void>; reject(e: ApiError): Promise<void> }[] = [];
    mock.api.orchestrator.readPermissionInput = (_ref, id) =>
      new Promise((resolve, reject) => reads.push({ id, resolve: (text) => act(async () => resolve(text)), reject: (e) => act(async () => reject(e)) }));
    const card = (p: { enabled?: boolean; resolution?: PermissionResolution | null }) => (
      <PermissionCard daemon={daemonId("d1")} sessionId={sessionId("s1")} held={{ prompt, resolution: p.resolution ?? null }} enabled={p.enabled ?? true} />
    );
    const { view, rerender } = renderWithApi(card(props), mock);
    await view;
    await act(async () => {});
    return { reads, update: (p: Parameters<typeof card>[0]) => act(async () => void rerender(card(p))) };
  }
  const showAll = () => screen.queryByRole("button", { name: "Show all of it" });

  it("says that the input is cut only when it is, waits and is no question", async () => {
    await mountCut();
    expect(screen.getByText("The input is cut.")).toBeTruthy();
    expect(showAll()).toBeTruthy();
  });

  it.each([
    [{ ...cut, input_truncated: false }, {}],
    [cut, { resolution: "allowed" as const }],
    [{ ...question(single), input_truncated: true }, {}],
  ])("offers no whole input when there is none to read %#", async (prompt, props) => {
    await mountCut(prompt, props);
    expect(showAll()).toBeNull();
    expect(screen.queryByText("The input is cut.")).toBeNull();
  });

  it("loads and shows the whole input, and closing keeps the note and the answers", async () => {
    const s = await mountCut();
    await act(async () => fireEvent.changeText(screen.getByTestId("permission-message"), "my note"));
    await press(showAll()!);
    expect(s.reads[0]?.id).toBe(5);
    expect(screen.getByText("Loading the whole input…")).toBeTruthy();
    await s.reads[0]!.resolve(WHOLE);
    const field = screen.getByTestId("permission-full-input");
    expect(field.props.value).toBe(WHOLE);
    expect(field.props.editable).toBe(false);
    await press(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByTestId("permission-full-input")).toBeNull();
    expect(screen.getByTestId("permission-message").props.value).toBe("my note");
    expect(isDisabled(screen.getByRole("button", { name: "Allow" }))).toBe(false);
  });

  it("keeps the loaded text when the request is answered elsewhere", async () => {
    const s = await mountCut();
    await press(showAll()!);
    await s.reads[0]!.resolve(WHOLE);
    await s.update({ resolution: "allowed" });
    expect(screen.getByTestId("permission-full-input").props.value).toBe(WHOLE);
  });

  it("tells a request that no longer waits from an input that could not be loaded", async () => {
    const s = await mountCut();
    await press(showAll()!);
    await s.reads[0]!.reject(new ApiError("timeout"));
    expect(screen.getByText("The whole input could not be loaded. The preview is cut.")).toBeTruthy();
    await s.update({ enabled: false });
    expect(isDisabled(screen.getByRole("button", { name: "Try again" }))).toBe(true);
    await s.update({ enabled: true });
    await press(screen.getByRole("button", { name: "Try again" }));
    await s.reads[1]!.reject(new ApiError("refused", "prompt_closed"));
    expect(screen.getByText("The request no longer waits for an answer, so its whole input is gone.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });

  it("lets a reader open it, and nobody while disconnected", async () => {
    const s = await mountCut(cut, { role: "viewer" });
    await press(showAll()!);
    await s.reads[0]!.resolve(WHOLE);
    expect(screen.getByTestId("permission-full-input").props.value).toBe(WHOLE);
    expect(screen.queryByRole("button", { name: "Allow" })).toBeNull();
    await press(screen.getByRole("button", { name: "Close" }));
    await s.update({ enabled: false });
    expect(isDisabled(showAll()!)).toBe(true);
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await mountCut();
    expect(screen.getByRole("button", { name: "Pokaż całość" })).toBeTruthy();
  });
});
