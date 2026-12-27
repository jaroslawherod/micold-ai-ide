// #2277 T022 (FR-009, FR-011): a Settings card is a labelled region with a heading title, an optional
// description, its content, and, when collapsible, a toggle that hides and shows the content.
import React from "react";
import { StyleSheet, Text } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { SettingsCard, SettingsColumns, columnsOf, columnsFor } from "../../src/ui/SettingsCard";
import { localeStore } from "../../src/i18n/localeStore";
import { shape } from "../../src/theme/tokens.generated";
import { renderWithApi } from "../support/renderWithApi";

describe("SettingsCard", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("is a region named by its title, with a heading, a description and its content", async () => {
    await renderWithApi(
      <SettingsCard testID="card" title="Git author" description="Who commits">
        <Text>inside</Text>
      </SettingsCard>,
    ).view;
    expect(screen.getAllByLabelText("Git author").map((n) => n.props.role)).toContain("region");
    expect(screen.getByRole("header", { name: "Git author" })).toBeOnTheScreen();
    expect(screen.getByText("Who commits")).toBeOnTheScreen();
    expect(screen.getByText("inside")).toBeOnTheScreen();
    expect(screen.getByTestId("card")).toBeOnTheScreen();
    expect(screen.queryByTestId("card-toggle")).toBeNull();
  });

  it("hides and shows its content with its toggle when collapsible, keeping its title", async () => {
    await renderWithApi(
      <SettingsCard testID="card" title="app" subtitle="remote:github.com/acme-org/app" collapsible>
        <Text>inside</Text>
      </SettingsCard>,
    ).view;
    expect(screen.getByText("remote:github.com/acme-org/app")).toBeOnTheScreen();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Hide app" })));
    expect(screen.queryByText("inside")).toBeNull();
    expect(screen.getByRole("header", { name: "app" })).toBeOnTheScreen();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Show app" })));
    expect(screen.getByText("inside")).toBeOnTheScreen();
  });

  it("names its toggle in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await renderWithApi(<SettingsCard title="app" collapsible />).view;
    expect(screen.getByRole("button", { name: "Ukryj: app" })).toBeOnTheScreen();
  });

  // #2381 M5.6: a section is a card and the only one; a group is a block under a divider.
  it("draws a section as a card and a group in it as a block under a divider", async () => {
    await renderWithApi(
      <SettingsCard testID="section" level="section" title="Projects">
        <SettingsCard testID="group" title="Git author" headingLevel={4} />
      </SettingsCard>,
    ).view;
    const style = (id: string) => StyleSheet.flatten(screen.getByTestId(id).props.style);
    expect(style("section")).toMatchObject({ borderWidth: 1, borderRadius: shape.medium });
    expect(style("group")).toMatchObject({ borderTopWidth: 1 });
    expect(style("group").borderRadius).toBeUndefined();
    expect(style("group").backgroundColor).toBeUndefined();
    const level = (name: string) => screen.getByRole("header", { name }).props["aria-level"];
    expect(level("Projects")).toBe(2);
    expect(level("Git author")).toBe(4);
  });

  it("fits as many columns as the window takes: three at most, one when narrow, no more than groups", () => {
    expect(columnsFor(1920, true, 10)).toBe(3);
    expect(columnsFor(1280, true, 10)).toBe(3);
    expect(columnsFor(1280, true, 2)).toBe(2);
    expect(columnsFor(900, true, 10)).toBe(2);
    expect(columnsFor(600, true, 10)).toBe(1);
    expect(columnsFor(599, false, 10)).toBe(1);
    expect(columnsFor(1280, true, 0)).toBe(1);
  });

  it("fills one column after the other by the groups' weights, and leaves none empty", () => {
    expect(columnsOf([1, 1, 1, 1, 1], 3)).toEqual([0, 0, 1, 1, 2]);
    expect(columnsOf([1, 1, 1, 1], 3)).toEqual([0, 0, 1, 2]);
    expect(columnsOf([1, 1], 2)).toEqual([0, 1]);
    // One tall group among nine others stands alone.
    expect(columnsOf([1, 1, 1, 1, 1, 1, 6, 1, 1, 1], 3)).toEqual([0, 0, 0, 0, 0, 0, 1, 2, 2, 2]);
    expect(columnsOf([1, 1, 1, 1, 1, 1, 6, 1, 1, 1], 2)).toEqual([0, 0, 0, 0, 0, 0, 1, 1, 1, 1]);
    expect(columnsOf([2, 3, 1, 1], 3)).toEqual([0, 1, 2, 2]);
    expect(columnsOf([1, 1, 1], 1)).toEqual([0, 0, 0]);
    expect(columnsOf([], 1)).toEqual([]);
  });

  it("shows every group of its columns, in order", async () => {
    await renderWithApi(
      <SettingsColumns>
        <Text>one</Text>
        {null}
        <Text>two</Text>
      </SettingsColumns>,
    ).view;
    expect(screen.getAllByText(/one|two/).map((n) => n.props.children)).toEqual(["one", "two"]);
  });
});
