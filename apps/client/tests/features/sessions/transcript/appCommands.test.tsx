// #2333: the composer handles /model and /effort itself: alone they open the choice's menu, with an argument
// they are a pick, checked as the chip's, and neither is sent to the CLI.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { renderWithApi } from "../../../support/renderWithApi";
import { boxWidth } from "../../../support/composer";

jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

type Answer = { refuse?: ApiError; hold?: boolean };

async function show({ model, answer = {} }: { model?: string; answer?: Answer } = {}) {
  const mock = createMockApi();
  const prompts: string[] = [];
  const models: (string | null)[] = [];
  const efforts: (string | null)[] = [];
  const reply = () => {
    if (answer.hold) return new Promise<void>(() => undefined);
    return answer.refuse ? Promise.reject(answer.refuse) : Promise.resolve();
  };
  let emit: (e: TranscriptEvent) => void = () => undefined;
  mock.api.orchestrator.openTranscript = () => ({ close: () => undefined, onEvent: (cb) => ((emit = cb), () => undefined) });
  mock.api.orchestrator.sendPrompt = async (_ref, text) => void prompts.push(text);
  mock.api.orchestrator.setModel = (_ref, picked) => (models.push(picked), reply());
  mock.api.orchestrator.setEffort = (_ref, picked) => (efforts.push(picked), reply());
  const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} {...(model ? { model } : {})} />, mock);
  await view;
  await act(async () => {});
  await act(async () => emit({ type: "opened", entries: [{ seq: 1, role: "assistant", kind: "text", text: "hello" }] }));
  return { prompts, models, efforts };
}

const input = () => screen.getByTestId("composer-input");
const draft = () => input().props.value as string;

async function submit(text: string) {
  await act(async () => fireEvent.changeText(input(), text));
  await act(async () => fireEvent(input(), "keyPress", { nativeEvent: { key: "Enter" }, preventDefault: () => undefined }));
}

describe.each([
  ["wide", 750],
  ["narrow", 360],
])("/model and /effort alone, %s form", (_form, width) => {
  it("opens the model's choices and sends nothing", async () => {
    const { prompts, models } = await show();
    await boxWidth(width);
    await submit("/model");
    expect(screen.getByTestId("model-chip-opus")).toBeTruthy();
    expect(draft()).toBe("");
    expect([prompts, models]).toEqual([[], []]);
  });

  it("opens the effort's choices and sends nothing", async () => {
    const { prompts, efforts } = await show();
    await boxWidth(width);
    await submit("/effort ");
    const id = width === 360 ? "composer-menu-effort" : "effort-chip";
    expect(screen.getByTestId(`${id}-high`)).toBeTruthy();
    expect(draft()).toBe("");
    expect([prompts, efforts]).toEqual([[], []]);
  });
});

describe("/model <name>", () => {
  it("is a pick of that name", async () => {
    const { prompts, models } = await show();
    await submit("/model opus");
    expect(models).toEqual(["opus"]);
    expect(prompts).toEqual([]);
    expect(draft()).toBe("");
  });

  it("picks Default with `default`", async () => {
    const { models } = await show({ model: "opus" });
    await submit("/model default");
    expect(models).toEqual([null]);
  });

  it("asks nothing for the model the session already has", async () => {
    const { prompts, models } = await show({ model: "opus" });
    await submit("/model opus");
    expect([prompts, models]).toEqual([[], []]);
    expect(draft()).toBe("");
  });

  it.each([
    ["/model two words", "A model name is one word, with no spaces."],
    ["/model -other", "A model name cannot start with “-”."],
    [`/model ${"x".repeat(129)}`, "A model name is at most 128 bytes."],
  ])("refuses %s, keeps the text and sends nothing", async (text, why) => {
    const { prompts, models } = await show();
    await submit(text);
    expect(screen.getByText(why)).toBeTruthy();
    expect(draft()).toBe(text);
    expect([prompts, models]).toEqual([[], []]);
  });

  it("says why a refused change was not made, as the chip does", async () => {
    await show({ answer: { refuse: new ApiError("daemon_unreachable") } });
    await submit("/model opus");
    expect(screen.getByText(/^The model was not changed\./)).toBeTruthy();
  });

  it("keeps the text while a change of model is in flight", async () => {
    const { prompts, models } = await show({ answer: { hold: true } });
    await submit("/model opus");
    await submit("/model haiku");
    expect(models).toEqual(["opus"]);
    expect(prompts).toEqual([]);
    expect(draft()).toBe("/model haiku");
  });
});

describe("/effort <level>", () => {
  it("is a pick of that level, in any case", async () => {
    const { prompts, efforts } = await show();
    await submit("/effort High");
    expect(efforts).toEqual(["high"]);
    expect(prompts).toEqual([]);
    expect(draft()).toBe("");
  });

  it("refuses a level the chip does not offer, keeps the text and sends nothing", async () => {
    const { prompts, efforts } = await show();
    await submit("/effort huge");
    expect(screen.getByText("huge is not an effort level. Use one of: default, low, medium, high, xhigh, max.")).toBeTruthy();
    expect(draft()).toBe("/effort huge");
    expect([prompts, efforts]).toEqual([[], []]);
    await act(async () => fireEvent.changeText(input(), "/effort hug"));
    expect(screen.queryByText(/is not an effort level/)).toBeNull();
  });

  it("says why a refused change was not made, as the chip does", async () => {
    await show({ answer: { refuse: new ApiError("daemon_unreachable") } });
    await submit("/effort low");
    expect(screen.getByText(/^The effort was not changed\./)).toBeTruthy();
  });
});
