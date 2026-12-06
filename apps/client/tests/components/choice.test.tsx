// #2198 FR-008: a Choice reports its checked state to assistive tech as `aria-checked`.
import React from "react";
import { render, screen } from "@testing-library/react-native";
import { Choice } from "../../src/components/Choice";

describe("Choice", () => {
  it("reports the selected option checked and the other unchecked", async () => {
    await render(
      <>
        <Choice label="One" checked onPress={() => undefined} />
        <Choice label="Two" checked={false} onPress={() => undefined} role="checkbox" />
      </>,
    );
    expect(screen.getByRole("radio", { name: "One" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Two" })).not.toBeChecked();
  });
});
