// 2296 T015 (FR-004, FR-009): the pill is an icon and a word, announced as a status.
import React from "react";
import { screen } from "@testing-library/react-native";
import { StatusPill } from "../../src/components/StatusPill";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

describe("StatusPill", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  it.each([
    ["running", "Running"],
    ["needsAnswer", "Needs your answer"],
    ["ended", "Ended"],
    ["disconnected", "Disconnected"],
  ] as const)("names %s with a word and has a status role", async (status, word) => {
    const { view } = renderWithApi(<StatusPill status={status} />);
    await view;
    expect(screen.getByRole("status")).toBeTruthy();
    expect(screen.getByText(word)).toBeTruthy();
  });
});
