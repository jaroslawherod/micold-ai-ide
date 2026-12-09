// 2296 T003 (FR-002, FR-010): the card's accessible name and expanded state, and its body.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { AvatarMark } from "../../src/components/AvatarMark";
import { ToolCard } from "../../src/components/ToolCard";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

describe("ToolCard", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("is a button named by its tool and status, collapsed until pressed", async () => {
    const { view } = renderWithApi(<ToolCard name="Bash" summary="npm test" status="failed" input={'Bash {"command":"npm test"}'} results={["1 failed"]} truncated />);
    await view;
    const header = screen.getByRole("button", { name: "Bash, Failed" });
    expect(header.props.accessibilityState).toMatchObject({ expanded: false, busy: false });
    expect(screen.queryByText("1 failed")).toBeNull();
    await act(async () => fireEvent.press(header));
    expect(screen.getByText("1 failed")).toBeTruthy();
    expect(screen.getByText('Bash {"command":"npm test"}')).toBeTruthy();
    expect(screen.getByText(/Shortened/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Bash, Failed" }).props.accessibilityState).toMatchObject({ expanded: true });
  });

  it("says a running call is busy and, opened, that it has no result yet", async () => {
    const { view } = renderWithApi(<ToolCard name="Bash" summary="ls" status="running" input="Bash ls" results={[]} />);
    await view;
    const header = screen.getByRole("button", { name: "Bash, Running" });
    expect(header.props.accessibilityState).toMatchObject({ busy: true });
    await act(async () => fireEvent.press(header));
    expect(screen.getByText("No result")).toBeTruthy();
  });

  it("shows the status word in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { view } = renderWithApi(<ToolCard name="Bash" summary="ls" status="done" input="Bash ls" results={["x"]} />);
    await view;
    expect(screen.getByRole("button", { name: "Bash, Gotowe" })).toBeTruthy();
  });
});

describe("AvatarMark", () => {
  it("is hidden from the accessibility tree", async () => {
    const { view } = renderWithApi(<AvatarMark />);
    await view;
    expect(screen.getByTestId("avatar-mark", { includeHiddenElements: true }).props.accessibilityElementsHidden).toBe(true);
    expect(screen.queryByRole("image")).toBeNull();
  });
});
