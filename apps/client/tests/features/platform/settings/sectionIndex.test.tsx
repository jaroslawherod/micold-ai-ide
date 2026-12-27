// #2277 T022 (FR-010): the section index lists its entries in order under its name, marks the current
// one and asks for the one picked; narrow, it is a row (horizontal) and still lists every entry.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { SectionIndex } from "../../../../src/features/platform/settings/SectionIndex";
import { renderWithApi } from "../../../support/renderWithApi";

const ENTRIES = [
  { id: "a", label: "Alpha" },
  { id: "b", label: "Beta" },
] as const;

describe("SectionIndex", () => {
  it.each([false, true])("lists the entries in order and marks the current one (horizontal: %s)", async (horizontal) => {
    const onSelect = jest.fn();
    await renderWithApi(<SectionIndex entries={ENTRIES} current="b" onSelect={onSelect} label="Sections" horizontal={horizontal} testIDPrefix="ix-" testID="index" />).view;
    expect(screen.getByTestId("index").props.accessibilityLabel).toBe("Sections");
    expect(screen.getByTestId("index").props.role).toBe("navigation");
    expect(screen.getAllByRole("link").map((l) => l.props.accessibilityLabel)).toEqual(["Alpha", "Beta"]);
    expect(screen.getByTestId("ix-b").props["aria-current"]).toBe("location");
    expect(screen.getByTestId("ix-a").props["aria-current"]).toBeUndefined();
    await act(async () => fireEvent.press(screen.getByTestId("ix-a")));
    expect(onSelect).toHaveBeenCalledWith("a");
  });
});
