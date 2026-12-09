// #2277 T022 (FR-009, FR-011): a Settings card is a labelled region with a heading title, an optional
// description, its content, and, when collapsible, a toggle that hides and shows the content.
import React from "react";
import { Text } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { SettingsCard } from "../../src/components/SettingsCard";
import { localeStore } from "../../src/i18n/localeStore";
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
});
