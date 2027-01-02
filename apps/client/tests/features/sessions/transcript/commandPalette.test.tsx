// #2061 T232: the slash-command palette in the composer (fallback list, plan.md *M6b design*).
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId, sessionId, type SessionCommand } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Composer } from "../../../../src/features/sessions/transcript/Composer";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

const settle = () =>
  act(async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  });

const SESSION: SessionCommand[] = [
  { name: "speckit-autopilot", kind: "skill", description: "Run a feature end to end" },
  { name: "review", kind: "skill" },
  { name: "review", kind: "custom" },
  { name: "doctor", kind: "built_in", terminal_only: "cli" },
];

async function open(commands: SessionCommand[] | null = null) {
  const mock = createMockApi();
  const sent: string[] = [];
  mock.api.orchestrator.sendPrompt = async (_ref, text) => {
    sent.push(text);
  };
  const { view, rerender } = renderWithApi(<Composer daemon={daemonId("d1")} sessionId={sessionId("s1")} enabled connected commands={commands} />, mock);
  await view;
  return Object.defineProperty(sent, "report", {
    value: (next: SessionCommand[]) => act(async () => rerender(<Composer daemon={daemonId("d1")} sessionId={sessionId("s1")} enabled connected commands={next} />)),
  }) as string[] & { report(next: SessionCommand[]): Promise<void> };
}
const type = (text: string) => act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), text));
const key = (k: string, ctrl = false) =>
  act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: k, ctrlKey: ctrl }, preventDefault: () => undefined }));
const rows = () => screen.queryAllByTestId(/^command-row-/).map((r) => r.props.testID.replace("command-row-", ""));

describe("command palette", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("opens on a slash, narrows by the typed name and closes once the draft is more than a name", async () => {
    await open();
    expect(screen.queryByTestId("command-palette")).toBeNull();
    await type("/");
    expect(rows()).toEqual(["clear", "compact", "context", "init", "usage", "config", "mcp", "agents", "login", "logout"]);
    await type("/co");
    expect(rows()).toEqual(["compact", "context", "config"]);
    await type("/compact now");
    expect(screen.queryByTestId("command-palette")).toBeNull();
  });

  it("says when nothing matches", async () => {
    await open();
    await type("/zzz");
    expect(rows()).toEqual([]);
    expect(screen.getByText("No command matches. The text is sent as typed.")).toBeTruthy();
  });

  it("moves the highlight with the arrows and fills the highlighted name on Enter, then sends on Enter", async () => {
    const sent = await open();
    await type("/co");
    expect(screen.getByTestId("command-row-compact").props.accessibilityState).toMatchObject({ selected: true });
    await key("ArrowDown");
    expect(screen.getByTestId("command-row-context").props.accessibilityState).toMatchObject({ selected: true });
    await key("ArrowUp");
    expect(screen.getByTestId("command-row-compact").props.accessibilityState).toMatchObject({ selected: true });
    await key("ArrowUp");
    expect(screen.getByTestId("command-row-config").props.accessibilityState).toMatchObject({ selected: true });
    await key("ArrowDown");
    await key("ArrowDown");
    await key("Enter");
    expect(screen.getByLabelText("Prompt").props.value).toBe("/context ");
    expect(screen.queryByTestId("command-palette")).toBeNull();
    await key("Enter");
    await settle();
    expect(sent).toEqual(["/context "]);
  });

  it("accepts on Tab and on a press, and closes on Escape until the text changes", async () => {
    await open();
    await type("/cl");
    await key("Tab");
    expect(screen.getByLabelText("Prompt").props.value).toBe("/clear ");
    await type("/i");
    await act(async () => fireEvent.press(screen.getByTestId("command-row-init")));
    expect(screen.getByLabelText("Prompt").props.value).toBe("/init ");
    await type("/u");
    await key("Escape");
    expect(screen.queryByTestId("command-palette")).toBeNull();
    await type("/us");
    expect(rows()).toEqual(["usage"]);
  });

  it("shows a terminal-only row with its reason and fills nothing for it", async () => {
    await open();
    await type("/log");
    expect(rows()).toEqual(["login", "logout"]);
    expect(screen.getAllByText("needs the terminal")).toHaveLength(2);
    expect(screen.getByText("Signing in to Claude Code needs the terminal's sign-in flow.")).toBeTruthy();
    await key("Enter");
    expect(screen.getByLabelText("Prompt").props.value).toBe("/log");
    expect(screen.getByText("/login needs Claude Code's terminal and was not sent. Signing in to Claude Code needs the terminal's sign-in flow.")).toBeTruthy();
  });

  it("Enter on an open palette picks and is consumed; after Escape it sends the text as typed", async () => {
    const sent = await open();
    const prevent = jest.fn();
    const press = (k: string) =>
      act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: k, ctrlKey: false }, preventDefault: prevent }));
    await type("/cl");
    await press("Enter");
    expect(prevent).toHaveBeenCalledTimes(1);
    expect(screen.getByLabelText("Prompt").props.value).toBe("/clear ");
    await type("/u");
    await press("Escape");
    prevent.mockClear();
    await press("Enter");
    expect(prevent).toHaveBeenCalledTimes(1);
    expect(sent).toEqual(["/u"]);
  });

  it("Alt+Enter and Shift+Enter on an open palette add a new line instead of picking a row", async () => {
    await open();
    const mod = (m: object) =>
      act(async () => fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter", ctrlKey: false, ...m }, preventDefault: () => undefined }));
    await type("/cl");
    await mod({ altKey: true });
    expect(screen.getByLabelText("Prompt").props.value).toBe("/cl\n");
    await type("/cl");
    await mod({ shiftKey: true });
    expect(screen.getByLabelText("Prompt").props.value).not.toBe("/clear ");
  });

  it("Alt+Enter after picking a command appends the new line at the end, not at a stale caret", async () => {
    await open();
    await type("/co");
    await act(async () => fireEvent(screen.getByLabelText("Prompt"), "selectionChange", { nativeEvent: { selection: { start: 1, end: 1 } } }));
    await key("Tab");
    expect(screen.getByLabelText("Prompt").props.value).toBe("/compact ");
    await act(async () =>
      fireEvent(screen.getByLabelText("Prompt"), "keyPress", { nativeEvent: { key: "Enter", ctrlKey: false, altKey: true }, preventDefault: () => undefined }),
    );
    expect(screen.getByLabelText("Prompt").props.value).toBe("/compact \n");
  });

  it("refuses to send a terminal-only command and keeps the draft; any other slash text is sent as written", async () => {
    const sent = await open();
    await type("/login");
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    await settle();
    expect(sent).toEqual([]);
    expect(screen.getByText("/login needs Claude Code's terminal and was not sent. Signing in to Claude Code needs the terminal's sign-in flow.")).toBeTruthy();
    expect(screen.getByLabelText("Prompt").props.value).toBe("/login");
    await type("/nonesuch args");
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    await settle();
    expect(sent).toEqual(["/nonesuch args"]);
  });

  it("is in Polish too", async () => {
    await open();
    await act(async () => localeStore.getState().setLocale("pl"));
    await act(async () => fireEvent.changeText(screen.getByLabelText("Polecenie"), "/zzz"));
    expect(screen.getByText("Żadne polecenie nie pasuje. Tekst zostanie wysłany bez zmian.")).toBeTruthy();
    await act(async () => fireEvent.changeText(screen.getByLabelText("Polecenie"), "/mcp"));
    expect(screen.getByText("wymaga terminala")).toBeTruthy();
  });

  it("lists the session's own commands with kind and description, both of one name (#2351)", async () => {
    await open(SESSION);
    await type("/");
    expect(rows()).toEqual(["review", "speckit-autopilot", "review", "doctor"]);
    expect(screen.getByText("Run a feature end to end")).toBeTruthy();
    expect(screen.getAllByText("skill")).toHaveLength(2);
    expect(screen.getByText("custom command")).toBeTruthy();
    expect(screen.getByText("built-in")).toBeTruthy();
    expect(screen.getByText("Claude Code runs this command only in its terminal.")).toBeTruthy();
    await type("/spe");
    await key("Enter");
    expect(screen.getByLabelText("Prompt").props.value).toBe("/speckit-autopilot ");
  });

  it("keeps the highlight on its row when the list changes, else takes the first (#2351)", async () => {
    const composer = await open(SESSION);
    const selected = () => screen.getAllByTestId(/^command-row-/).findIndex((r) => r.props.accessibilityState.selected);
    await type("/");
    await key("ArrowDown");
    await composer.report([{ name: "aaa", kind: "skill" }, ...SESSION]);
    expect(rows()[selected()]).toBe("speckit-autopilot");
    await composer.report([{ name: "aaa", kind: "skill" }, { name: "bbb", kind: "skill" }]);
    expect(selected()).toBe(0);
  });
});
