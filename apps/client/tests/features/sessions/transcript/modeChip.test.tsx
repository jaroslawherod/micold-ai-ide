// #2206 T019 (FR-009, FR-013, FR-014, FR-017): the session view's mode chip beside the effort chip:
// it names the session's mode, a change is sent, Bypass asks first, a refusal is shown, and the
// Auto-unavailable notice is shown in both languages.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type PermissionMode, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { localeStore } from "../../../../src/i18n/localeStore";
import { boxWidth, pickFromComposerMenu } from "../../../support/composerMenu";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

async function show(props: { permissionMode?: PermissionMode; autoUnavailable?: boolean } = {}, refuse?: ApiError) {
  const mock = createMockApi();
  const modes: PermissionMode[] = [];
  let emit: (e: TranscriptEvent) => void = () => undefined;
  mock.api.orchestrator.openTranscript = () => ({ close: () => undefined, onEvent: (cb) => ((emit = cb), () => undefined) });
  mock.api.orchestrator.setPermissionMode = async (_ref, mode) => {
    modes.push(mode);
    if (refuse) throw refuse;
  };
  const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} {...props} />, mock);
  await view;
  await act(async () => {});
  await act(async () => emit({ type: "opened", entries: [{ seq: 1, role: "assistant", kind: "text", text: "hello" }] }));
  return { modes };
}

describe("mode chip", () => {
  afterEach(() => localeStore.getState().setLocale("en"));

  it("sits beside the effort chip and Send, naming the session's mode", async () => {
    await show({ permissionMode: "auto" });
    const row = screen.getByTestId("composer-actions");
    expect(within(row).getByTestId("mode-chip")).toBeTruthy();
    expect(within(row).getByTestId("effort-chip")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mode: Auto" })).toBeTruthy();
  });

  it("shows Default for a session row that reports no mode", async () => {
    await show();
    expect(screen.getByRole("button", { name: "Mode: Default" })).toBeTruthy();
  });

  it("sends a mode picked from the + menu of a narrow box, whose entry names the current one (3030)", async () => {
    const { modes } = await show({ permissionMode: "auto" });
    await boxWidth(360);
    expect(screen.queryByTestId("mode-chip")).toBeNull();
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    expect(screen.getByTestId("composer-menu-mode")).toHaveTextContent(/Mode: Auto/);
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu-mode")));
    expect(screen.getByTestId("composer-menu-mode-auto")).toBeSelected();
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu-mode-plan")));
    expect(modes).toEqual(["plan"]);
  });

  it("asks before Bypass from the + menu too, and keeps the question when the box gets wide (3030)", async () => {
    const { modes } = await show({ permissionMode: "auto" });
    await boxWidth(360);
    await pickFromComposerMenu("composer-menu-mode", "bypass");
    await boxWidth(900);
    await act(async () => fireEvent.press(screen.getByTestId("bypass-confirm-use")));
    expect(modes).toEqual(["bypass"]);
  });

  it("says a refused change above the box, from either form (3030)", async () => {
    await show({ permissionMode: "default" }, new ApiError("refused", "daemon_needs_upgrade"));
    await boxWidth(360);
    await pickFromComposerMenu("composer-menu-mode", "auto");
    expect(within(screen.getByTestId("composer-notes")).getByText(/The mode was not changed\./)).toBeTruthy();
    await boxWidth(900);
    expect(within(screen.getByTestId("composer-notes")).getByText(/The mode was not changed\./)).toBeTruthy();
  });

  it("sends the chosen mode", async () => {
    const { modes } = await show({ permissionMode: "auto" });
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip")));
    await act(async () => fireEvent.press(screen.getByText("Plan")));
    expect(modes).toEqual(["plan"]);
  });

  it("asks before Bypass, naming its effect, and leaves the mode when cancelled", async () => {
    const { modes } = await show({ permissionMode: "auto" });
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip")));
    await act(async () => fireEvent.press(screen.getByText("Bypass")));
    expect(screen.getByText(/without asking you first/)).toBeTruthy();
    expect(modes).toEqual([]);
    await act(async () => fireEvent.press(screen.getByTestId("bypass-cancel")));
    expect(screen.queryByTestId("bypass-confirm")).toBeNull();
    expect(modes).toEqual([]);
  });

  it("sends Bypass once confirmed", async () => {
    const { modes } = await show({ permissionMode: "auto" });
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip")));
    await act(async () => fireEvent.press(screen.getByText("Bypass")));
    await act(async () => fireEvent.press(screen.getByTestId("bypass-confirm-use")));
    expect(modes).toEqual(["bypass"]);
  });

  it("says a refused change was not made, with the reason", async () => {
    await show({ permissionMode: "default" }, new ApiError("refused", "daemon_needs_upgrade"));
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip")));
    await act(async () => fireEvent.press(screen.getByText("Auto")));
    expect(screen.getByText(/The mode was not changed\./)).toBeTruthy();
    expect(screen.getByText(/This daemon is too old to run sessions in Auto\. Update it, or choose another mode\./)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mode: Default" })).toBeTruthy();
  });

  it("shows the Auto-unavailable notice only when the CLI fell back", async () => {
    await show({ permissionMode: "default" });
    expect(screen.queryByTestId("mode-auto-unavailable")).toBeNull();
  });

  it("sends the mode again when picked while the Auto-unavailable notice shows", async () => {
    const { modes } = await show({ permissionMode: "default", autoUnavailable: true });
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip")));
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip-default")));
    expect(modes).toEqual(["default"]);
  });

  it("does not send the mode it already has when no notice shows", async () => {
    const { modes } = await show({ permissionMode: "default" });
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip")));
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip-default")));
    expect(modes).toEqual([]);
  });

  it("drops a refusal once the session's mode changes, and the notice once the CLI no longer fell back", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.openTranscript = () => ({ close: () => undefined, onEvent: () => () => undefined });
    mock.api.orchestrator.setPermissionMode = async () => {
      throw new ApiError("refused", "daemon_needs_upgrade");
    };
    const el = (props: { permissionMode: PermissionMode; autoUnavailable: boolean }) => <TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} {...props} />;
    const { view, rerender } = renderWithApi(el({ permissionMode: "default", autoUnavailable: true }), mock);
    await view;
    await act(async () => {});
    await act(async () => fireEvent.press(screen.getByTestId("mode-chip")));
    await act(async () => fireEvent.press(screen.getByText("Auto")));
    expect(screen.getByText(/The mode was not changed\./)).toBeTruthy();
    await act(async () => rerender(el({ permissionMode: "plan", autoUnavailable: false })));
    expect(screen.queryByText(/The mode was not changed\./)).toBeNull();
    expect(screen.queryByTestId("mode-auto-unavailable")).toBeNull();
  });

  it("shows the Auto-unavailable notice in English and in Polish", async () => {
    await show({ permissionMode: "default", autoUnavailable: true });
    expect(screen.getByTestId("mode-auto-unavailable")).toHaveTextContent(/Auto is not available for this session.*as in Default/);
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(screen.getByTestId("mode-auto-unavailable")).toHaveTextContent(/Auto nie jest dostępne dla tej sesji/);
    expect(screen.getByRole("button", { name: "Tryb: Domyślny" })).toBeTruthy();
  });
});
