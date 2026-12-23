// #1737: the Model chip shows the resolved model's family and version.
import React from "react";
import { screen } from "@testing-library/react-native";
import { daemonId, sessionId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ModelChip } from "../../src/features/transcript/SessionChoiceChips";
import { renderWithApi } from "../support/renderWithApi";

describe("ModelChip with a resolved id", () => {
  it("shows the version of the resolved model, also when the pick is Default", async () => {
    const { view } = renderWithApi(<ModelChip daemon={daemonId("d1")} sessionId={sessionId("s9")} model={undefined} resolved="claude-sonnet-5-5" enabled />, createMockApi());
    await view;
    expect(screen.getByRole("button", { name: "Model: Sonnet 5.5" })).toBeTruthy();
  });
});
