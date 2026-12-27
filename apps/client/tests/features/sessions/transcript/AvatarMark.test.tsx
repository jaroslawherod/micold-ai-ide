// 2296 FR-008: the assistant's avatar is decoration, hidden from the accessibility tree.
import React from "react";
import { screen } from "@testing-library/react-native";
import { AvatarMark } from "../../../../src/features/sessions/transcript/AvatarMark";
import { renderWithApi } from "../../../support/renderWithApi";

describe("AvatarMark", () => {
  it("is hidden from the accessibility tree", async () => {
    const { view } = renderWithApi(<AvatarMark />);
    await view;
    expect(screen.getByTestId("avatar-mark", { includeHiddenElements: true }).props.accessibilityElementsHidden).toBe(true);
    expect(screen.queryByRole("image")).toBeNull();
  });
});
