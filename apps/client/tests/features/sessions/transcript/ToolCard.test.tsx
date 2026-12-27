// 2296 T003 (FR-002, FR-010): the card's accessible name and expanded state, and its body.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ToolCard } from "../../../../src/features/sessions/transcript/ToolCard";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

describe("ToolCard", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("is a button named by its tool and status, collapsed until pressed", async () => {
    const { view } = renderWithApi(<ToolCard name="Bash" summary="npm test" status="done" input={'Bash {"command":"npm test"}'} results={["1 passed"]} truncated />);
    await view;
    const header = screen.getByRole("button", { name: "Bash, Done" });
    expect(header.props.accessibilityState).toMatchObject({ expanded: false, busy: false });
    expect(screen.queryByText("1 passed")).toBeNull();
    await act(async () => fireEvent.press(header));
    expect(screen.getByText("1 passed")).toBeTruthy();
    expect(screen.getByText('Bash {"command":"npm test"}')).toBeTruthy();
    expect(screen.getByText(/Shortened/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Bash, Done" }).props.accessibilityState).toMatchObject({ expanded: true });
  });

  // #2381 M5.3 (US4 scenario 3, R-TCARD-1, R-STATE-3): the failing item is the one the reader needs.
  it("is open when it failed, and folds when pressed", async () => {
    const { view } = renderWithApi(<ToolCard name="Bash" summary="npm test" status="failed" input={'Bash {"command":"npm test"}'} results={["1 failed"]} />);
    await view;
    const header = screen.getByRole("button", { name: "Bash, Failed" });
    expect(header.props.accessibilityState).toMatchObject({ expanded: true, busy: false });
    expect(screen.getByText("1 failed")).toBeTruthy();
    await act(async () => fireEvent.press(header));
    expect(screen.getByRole("button", { name: "Bash, Failed" }).props.accessibilityState).toMatchObject({ expanded: false });
    expect(screen.queryByText("1 failed")).toBeNull();
  });

  it("opens itself when a running call fails, but keeps a choice the reader made", async () => {
    const card = (status: "running" | "failed") => <ToolCard name="Bash" summary="ls" status={status} input="Bash ls" results={status === "failed" ? ["boom"] : []} />;
    const { view, rerender } = renderWithApi(card("running"));
    await view;
    expect(screen.queryByText("No result yet")).toBeNull();
    await act(async () => rerender(card("failed")));
    expect(screen.getByText("boom")).toBeTruthy();
    await act(async () => rerender(card("running")));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Bash, Running" })));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Bash, Running" })));
    await act(async () => rerender(card("failed")));
    expect(screen.queryByText("boom")).toBeNull();
  });

  it("says a running call is busy and, opened, that it has no result yet", async () => {
    const { view } = renderWithApi(<ToolCard name="Bash" summary="ls" status="running" input="Bash ls" results={[]} />);
    await view;
    const header = screen.getByRole("button", { name: "Bash, Running" });
    expect(header.props.accessibilityState).toMatchObject({ busy: true });
    await act(async () => fireEvent.press(header));
    expect(screen.getByText("No result yet")).toBeTruthy();
  });

  it("shows the status word in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { view } = renderWithApi(<ToolCard name="Bash" summary="ls" status="done" input="Bash ls" results={["x"]} />);
    await view;
    expect(screen.getByRole("button", { name: "Bash, Gotowe" })).toBeTruthy();
  });
});
