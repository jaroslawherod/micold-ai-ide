// 2296 T003 (FR-002, FR-010): the card's accessible name and expanded state, and its body.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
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
    expect(screen.getByText("No result yet")).toBeTruthy();
  });

  it("shows the status word in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { view } = renderWithApi(<ToolCard name="Bash" summary="ls" status="done" input="Bash ls" results={["x"]} />);
    await view;
    expect(screen.getByRole("button", { name: "Bash, Gotowe" })).toBeTruthy();
  });

  const ASK = 'AskUserQuestion {"questions":[{"question":"Keep running?","header":"Run","options":[{"label":"Yes","description":"carry on"},{"label":"No"}]}]}';

  it("shows a question call as its question, header and options, awaiting an answer, not as JSON (2487)", async () => {
    const { view } = renderWithApi(<ToolCard name="AskUserQuestion" summary="Keep running?" status="running" input={ASK} results={[]} />);
    await view;
    const header = screen.getByRole("button", { name: "AskUserQuestion, Awaiting your answer" });
    expect(screen.getByText("Keep running?")).toBeTruthy();
    await act(async () => fireEvent.press(header));
    expect(screen.getByText("Run")).toBeTruthy();
    expect(screen.getByText("Yes")).toBeTruthy();
    expect(screen.getByText(/carry on/)).toBeTruthy();
    expect(screen.getByText("No")).toBeTruthy();
    expect(screen.queryByText(/"questions"/)).toBeNull();
    expect(screen.queryByText("No result yet")).toBeNull();
  });

  it("says an unanswered question ended without an answer, in Polish too (2487)", async () => {
    const { view } = renderWithApi(<ToolCard name="AskUserQuestion" summary="Keep running?" status="noResult" input={ASK} results={[]} />);
    await view;
    expect(screen.getByRole("button", { name: "AskUserQuestion, No answer" })).toBeTruthy();
    localeStore.getState().setLocale("pl");
    await act(async () => {});
    expect(screen.getByRole("button", { name: "AskUserQuestion, Brak odpowiedzi" })).toBeTruthy();
  });
});
