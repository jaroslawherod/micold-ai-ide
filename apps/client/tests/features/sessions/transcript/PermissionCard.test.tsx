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
