// #1737: the Model chip shows the resolved model's family and version.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId, sessionId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChoiceChip } from "../../../../src/features/sessions/transcript/ChoiceChip";
import { useModelChoice, type ModelChoiceInput } from "../../../../src/features/sessions/transcript/SessionChoiceChips";
import { renderWithApi } from "../../../support/renderWithApi";

function ModelChip(props: ModelChoiceInput) {
  const { label, value, options, onChange, dialog } = useModelChoice(props);
  return (
    <>
      <ChoiceChip testID="model-chip" label={label} value={value} options={options} onChange={onChange} />
      {dialog}
    </>
  );
}

describe("ModelChip with a resolved id", () => {
  it("shows the version of the resolved model, also when the pick is Default", async () => {
    const { view } = renderWithApi(<ModelChip daemon={daemonId("d1")} sessionId={sessionId("s9")} model={undefined} resolved="claude-sonnet-5-5" enabled />, createMockApi());
    await view;
    expect(screen.getByRole("button", { name: "Model: Sonnet 5.5" })).toBeTruthy();
  });

  it("offers the agent's own list, named by its display names (#1737)", async () => {
    const models = [{ value: "default", displayName: "Default (recommended)" }, { value: "sonnet", displayName: "Sonnet" }];
    const { view } = renderWithApi(<ModelChip daemon={daemonId("d1")} sessionId={sessionId("s9")} model="sonnet" models={models} resolved="claude-sonnet-5-6" enabled />, createMockApi());
    await view;
    expect(screen.getByRole("button", { name: "Model: Sonnet 5.6" })).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("model-chip")));
    expect(screen.getByTestId("model-chip-default")).toBeTruthy();
    expect(screen.queryByTestId("model-chip-opus")).toBeNull();
  });
});
