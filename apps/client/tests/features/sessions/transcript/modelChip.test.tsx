// #2344 T015 (US1, US3-2, FR-001, FR-003, FR-005, FR-006): the composer's Model chip shows under the
// bar without opening any menu, names the session row's model, sends a pick, and says why a change
// was refused while it keeps showing the row's model.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { openChoice } from "../../../support/composer";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

type Answer = { refuse?: ApiError; hold?: boolean };

/** The transcript of `ref` with the model `model`; `answer` decides how setModel answers. */
async function show(model?: string, answer: Answer = {}) {
  const mock = createMockApi();
  const models: (string | null)[] = [];
  let emit: (e: TranscriptEvent) => void = () => undefined;
  mock.api.orchestrator.openTranscript = () => ({ close: () => undefined, onEvent: (cb) => ((emit = cb), () => undefined) });
  mock.api.orchestrator.setModel = (_ref, picked) => {
    models.push(picked);
    if (answer.hold) return new Promise<void>(() => undefined);
    return answer.refuse ? Promise.reject(answer.refuse) : Promise.resolve();
  };
  const el = (m?: string) => <TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} {...(m ? { model: m } : {})} />;
  const { view, rerender } = renderWithApi(el(model), mock);
  await view;
  await act(async () => {});
  await act(async () => emit({ type: "opened", entries: [{ seq: 1, role: "assistant", kind: "text", text: "hello" }] }));
  return { mock, models, emit: (e: TranscriptEvent) => act(async () => emit(e)), rerender: (m?: string) => act(async () => rerender(el(m))) };
}

async function pick(option: string) {
  await openChoice("model");
  await act(async () => fireEvent.press(screen.getByTestId(`composer-menu-model-${option}`)));
}

describe("model chip", () => {
  it("reads Default for a session without a model, with no menu opened (US1-1)", async () => {
    await show();
    expect(within(screen.getByTestId("composer-actions")).getByTestId("composer-menu")).toHaveTextContent("Default");
    expect(screen.getByRole("button", { name: /Model: Default( ·|$)/ })).toBeTruthy();
  });

  it("offers Default, Sonnet, Opus and Haiku, the current one selected (US1-2)", async () => {
    await show("opus");
    await openChoice("model");
    for (const option of ["default", "sonnet", "opus", "haiku"]) {
      const item = expect(screen.getByTestId(`composer-menu-model-${option}`));
      if (option === "opus") item.toBeSelected();
      else item.not.toBeSelected();
    }
  });

  it("shows a name set elsewhere as is, listed as the selected fifth option (US1-5)", async () => {
    await show("claude-opus-4-1");
    expect(screen.getByRole("button", { name: /Model: Opus 4.1( ·|$)/ })).toBeTruthy();
    await openChoice("model");
    expect(screen.getByTestId("composer-menu-model-claude-opus-4-1")).toBeSelected();
    expect(screen.getByTestId("composer-menu-model-haiku")).not.toBeSelected();
  });

  it("sends a pick, null for Default, and changes its label only with the row (US1-3)", async () => {
    const { models, rerender } = await show();
    await pick("opus");
    expect(models).toEqual(["opus"]);
    expect(screen.getByRole("button", { name: /Model: Default( ·|$)/ })).toBeTruthy();
    await rerender("opus");
    expect(screen.getByRole("button", { name: /Model: Opus( ·|$)/ })).toBeTruthy();
    await pick("default");
    expect(models).toEqual(["opus", null]);
  });

  it("follows a model changed elsewhere, sending nothing (US3-1, T026)", async () => {
    const { models, rerender } = await show();
    expect(screen.getByRole("button", { name: /Model: Default( ·|$)/ })).toBeTruthy();
    await rerender("opus");
    expect(screen.getByRole("button", { name: /Model: Opus( ·|$)/ })).toBeTruthy();
    expect(models).toEqual([]);
  });

  it("says an invalid model was not changed, with the reason, and keeps the row's model (US1-6)", async () => {
    await show("sonnet", { refuse: new ApiError("refused", "invalid_model") });
    await pick("opus");
    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent(/The model was not changed\./);
    expect(alert).toHaveTextContent(/That model name is not valid\./);
    expect(screen.getByRole("button", { name: /Model: Sonnet( ·|$)/ })).toBeTruthy();
  });

  it("shows the daemon's generic refusal the same way (US1-6, FR-005)", async () => {
    await show(undefined, { refuse: new ApiError("refused", "refused") });
    await pick("haiku");
    expect(screen.getByRole("alert")).toHaveTextContent(/The model was not changed\..*The daemon refused the request\./);
    expect(screen.getByRole("button", { name: /Model: Default( ·|$)/ })).toBeTruthy();
  });

  it("drops a shown failure once the model changes from elsewhere (US3-2, FR-006)", async () => {
    const { rerender } = await show(undefined, { refuse: new ApiError("refused", "refused") });
    await pick("opus");
    expect(screen.getByText(/The model was not changed\./)).toBeTruthy();
    await rerender("haiku");
    expect(screen.queryByText(/The model was not changed\./)).toBeNull();
    expect(screen.getByRole("button", { name: /Model: Haiku( ·|$)/ })).toBeTruthy();
  });

  it("stays enabled while a turn runs, so a pick during it is sent (US1-4)", async () => {
    const { mock, models } = await show();
    mock.api.orchestrator.sendPrompt = () => new Promise<void>(() => undefined);
    await act(async () => fireEvent.changeText(screen.getByTestId("composer-input"), "go"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Send" })));
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    expect(screen.getByTestId("composer-menu-model")).not.toBeDisabled();
    await pick("opus");
    expect(models).toEqual(["opus"]);
  });

  it("is disabled while its own request runs, the effort and mode chips still usable", async () => {
    await show(undefined, { hold: true });
    await pick("opus");
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    expect(screen.getByTestId("composer-menu-model")).toBeDisabled();
    expect(screen.getByTestId("composer-menu-effort")).not.toBeDisabled();
    expect(screen.getByTestId("composer-menu-mode")).not.toBeDisabled();
  });

  it("is disabled while the composer is not enabled", async () => {
    const { emit } = await show();
    await emit({ type: "closed" });
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    expect(screen.getByTestId("composer-menu-model")).toBeDisabled();
  });

  it("ends the options with Other model…, which opens the name dialog; nothing is sent for a bad name (#1737)", async () => {
    const { models } = await show();
    await openChoice("model");
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu-model--other")));
    const input = screen.getByTestId("model-name-input");
    await act(async () => fireEvent.changeText(input, "my model"));
    expect(screen.getByTestId("model-name-problem")).toHaveTextContent("A model name is one word, with no spaces.");
    expect(screen.getByTestId("model-name-confirm")).toBeDisabled();
    await act(async () => fireEvent.changeText(input, "-x"));
    expect(screen.getByTestId("model-name-problem")).toHaveTextContent(/cannot start with/);
    await act(async () => fireEvent.changeText(input, "a".repeat(129)));
    expect(screen.getByTestId("model-name-problem")).toHaveTextContent(/at most 128 bytes/);
    expect(models).toEqual([]);
  });

  it("sends a valid typed name and closes the dialog (#1737)", async () => {
    const { models } = await show();
    await openChoice("model");
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu-model--other")));
    await act(async () => fireEvent.changeText(screen.getByTestId("model-name-input"), "claude-opus-4-7"));
    await act(async () => fireEvent.press(screen.getByTestId("model-name-confirm")));
    expect(models).toEqual(["claude-opus-4-7"]);
    expect(screen.queryByTestId("model-name")).toBeNull();
  });

  it("cancelling the name dialog sends nothing (#1737)", async () => {
    const { models } = await show();
    await openChoice("model");
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu-model--other")));
    await act(async () => fireEvent.press(screen.getByTestId("model-name-cancel")));
    expect(models).toEqual([]);
    expect(screen.queryByTestId("model-name")).toBeNull();
  });

  it("marks a model change and a refusal in the transcript (#1737)", async () => {
    const { emit } = await show();
    await emit({
      type: "entries",
      entries: [
        { seq: 2, role: "system", kind: "model_changed", text: "claude-sonnet-5-5" },
        { seq: 3, role: "system", kind: "model_refused", text: "Model 'gpt-9' not found", model: "gpt-9" },
      ],
    });
    expect(screen.getByTestId("transcript-model-changed")).toHaveTextContent("Model: Sonnet 5.5");
    expect(screen.getByTestId("transcript-model-refused")).toHaveTextContent("Model gpt-9 not used: Model 'gpt-9' not found");
  });
});
