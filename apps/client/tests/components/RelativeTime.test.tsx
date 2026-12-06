// 2174 T051 (FR-017, contracts/client-ui.md RelativeTime): "3 hours ago" through the translator,
// focusable, the full date and time in a tooltip on hover and focus.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { RelativeTime } from "../../src/components/RelativeTime";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

const NOW = Date.UTC(2026, 11, 5, 15, 0, 0);
const AT = NOW - 3 * 3600 * 1000;

describe("RelativeTime", () => {
  beforeEach(() => {
    jest.useFakeTimers({ now: NOW });
    localeStore.getState().setLocale("en");
  });
  afterEach(() => jest.useRealTimers());

  async function show() {
    const { view } = renderWithApi(<RelativeTime at={AT} testID="seen" />);
    await view;
  }

  it("reads as relative time", async () => {
    await show();
    expect(screen.getByTestId("seen")).toHaveTextContent("3 hours ago");
  });

  it("is focusable", async () => {
    await show();
    expect(screen.getByTestId("seen").props.focusable).not.toBe(false);
    expect(screen.getByTestId("seen").props.accessible).toBe(true);
  });

  it.each([
    ["hover", "hoverIn"],
    ["focus", "focus"],
  ])("shows the full date and time in a tooltip on %s", async (_how, event) => {
    await show();
    expect(screen.queryByTestId("tooltip")).toBeNull();
    await act(async () => fireEvent(screen.getByTestId("seen"), event));
    const full = new Intl.DateTimeFormat("en", { dateStyle: "medium", timeStyle: "short" }).format(new Date(AT));
    expect(screen.getByTestId("tooltip")).toHaveTextContent(full);
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await show();
    expect(screen.getByTestId("seen")).toHaveTextContent("3 godziny temu");
  });
});
