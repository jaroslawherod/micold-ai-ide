// #1957 T043: an ordered list of steps, each marked done, current, failed or waiting by a word and a glyph, never colour alone.
import React from "react";
import { screen, within } from "@testing-library/react-native";
import { StepProgress } from "../../../src/features/fleet/StepProgress";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

const steps = [
  { id: "a", label: "Create secrets" },
  { id: "b", label: "Create volume" },
  { id: "c", label: "Create pod" },
];

describe("StepProgress", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("marks the steps before the current one done, the current one in progress and the rest waiting", async () => {
    const { view } = renderWithApi(<StepProgress steps={steps} current="b" />);
    await view;
    const items = screen.getAllByRole("listitem");
    expect(items).toHaveLength(3);
    expect(within(items[0]!).getByText("Done")).toBeTruthy();
    expect(within(items[1]!).getByText("In progress")).toBeTruthy();
    expect(within(items[2]!).getByText("Waiting")).toBeTruthy();
    expect(screen.getByLabelText("Create volume: In progress")).toBeTruthy();
  });

  it("marks the failed step failed, the ones before it done and the ones after it waiting", async () => {
    const { view } = renderWithApi(<StepProgress steps={steps} failed="b" />);
    await view;
    const items = screen.getAllByRole("listitem");
    expect(within(items[0]!).getByText("Done")).toBeTruthy();
    expect(within(items[1]!).getByText("Failed")).toBeTruthy();
    expect(within(items[2]!).getByText("Waiting")).toBeTruthy();
  });

  it("marks every step done when none is current or failed and `complete` is set", async () => {
    const { view } = renderWithApi(<StepProgress steps={steps} complete />);
    await view;
    expect(screen.getAllByText("Done")).toHaveLength(3);
  });

  it("marks every step waiting when nothing has started", async () => {
    const { view } = renderWithApi(<StepProgress steps={steps} />);
    await view;
    expect(screen.getAllByText("Waiting")).toHaveLength(3);
  });

  it("shows a step's detail text when given", async () => {
    const { view } = renderWithApi(<StepProgress steps={[{ id: "a", label: "Create pod", detail: "2.1 s" }]} current="a" />);
    await view;
    expect(screen.getByText("2.1 s")).toBeTruthy();
  });
});
