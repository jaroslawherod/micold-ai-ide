// #2061 M6c (T238): the default prompt template in a daemon's settings: shown with its placeholder
// help, saved as written, and a refused save says why and leaves what the daemon holds.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { SettingsDialog } from "../../src/features/settings/SettingsDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);

async function openSettings(mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsDialog visible onDismiss={() => undefined} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

describe("default prompt template (#2061 M6c)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the field empty with the placeholders named", async () => {
    await openSettings();
    expect(screen.getAllByLabelText("Default first prompt")[0]!.props.value).toBe("");
    expect(screen.getAllByTestId("settings-template-help")[0]).toHaveTextContent(/\{issue\}/);
    expect(screen.getAllByTestId("settings-template-help")[0]).toHaveTextContent(/\{branch\}/);
  });

  it("saves the text as written on Save and shows what the daemon answered", async () => {
    const mock = await openSettings();
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Default first prompt")[0]!, "Fix {issue}: {issue_title}\n"));
    await act(async () => fireEvent.press(screen.getAllByRole("button", { name: "Save prompt template" })[0]!));
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).defaultPromptTemplate).toBe("Fix {issue}: {issue_title}\n");
    expect(screen.getAllByTestId("settings-template-saved")[0]).toHaveTextContent("Saved");
  });

  it("starts from what the daemon holds", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { defaultPromptTemplate: "Work on {branch}" });
    await openSettings(mock);
    expect(screen.getAllByLabelText("Default first prompt")[0]!.props.value).toBe("Work on {branch}");
  });

  it("says why a save was refused and keeps the daemon's text", async () => {
    const mock = createMockApi();
    mock.control.failSettingsSave(true);
    await openSettings(mock);
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Default first prompt")[0]!, "x"));
    await act(async () => fireEvent.press(screen.getAllByRole("button", { name: "Save prompt template" })[0]!));
    expect(screen.getAllByRole("alert")[0]).toHaveTextContent("Not saved: The daemon refused: a file operation failed.");
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).defaultPromptTemplate).toBe("");
  });

  it("refuses a template that does not parse, naming the placeholder, and keeps the daemon's text", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { defaultPromptTemplate: "Work on {branch}" });
    await openSettings(mock);
    const field = () => screen.getAllByLabelText("Default first prompt")[0]!;
    const save = () => fireEvent.press(screen.getAllByRole("button", { name: "Save prompt template" })[0]!);
    await act(async () => fireEvent.changeText(field(), "Fix {issu}"));
    await act(async () => save());
    expect(screen.getAllByRole("alert")[0]).toHaveTextContent("Not saved: Unknown placeholder {issu}. Valid placeholders: {issue} {issue_title} {issue_body} {branch} {type} {name}.");
    await act(async () => fireEvent.changeText(field(), "Fix {issue"));
    await act(async () => save());
    expect(screen.getAllByRole("alert")[0]).toHaveTextContent("Not saved: The prompt template has a lone brace. Write a literal brace as {{ or }}.");
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).defaultPromptTemplate).toBe("Work on {branch}");
    expect(screen.queryAllByTestId("settings-template-saved")).toHaveLength(0);
  });

  it("does not keep showing Saved once a later save of the same text is refused", async () => {
    const mock = await openSettings();
    const save = () => fireEvent.press(screen.getAllByRole("button", { name: "Save prompt template" })[0]!);
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Default first prompt")[0]!, "Fix {issue}"));
    await act(async () => save());
    expect(screen.getAllByTestId("settings-template-saved")[0]).toHaveTextContent("Saved");
    mock.control.failSettingsSave(true);
    await act(async () => save());
    expect(screen.getAllByRole("alert")[0]).toHaveTextContent(/^Not saved: /);
    expect(screen.queryAllByTestId("settings-template-saved")).toHaveLength(0);
  });

  it("names a literal brace in its help", async () => {
    await openSettings();
    expect(screen.getAllByTestId("settings-template-help")[0]).toHaveTextContent(/Write a literal brace as \{\{ or \}\}\./);
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    expect(screen.getAllByLabelText("Domyślny pierwszy prompt")[0]).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "Zapisz szablon promptu" })[0]).toBeTruthy();
  });
});
