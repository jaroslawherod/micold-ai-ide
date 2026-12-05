// 2174 T015 (US3 scenario 1; FR-009, SC-004): every dialog closes on Escape as its Cancel would, and
// one busy with a request stays open, as its disabled Cancel does.
import React, { type ReactElement } from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId, projectId, sessionId, type Project, type Session } from "@micold/protocol";
import { QuickSwitcher } from "../../src/features/navigation/QuickSwitcher";
import { AddProjectDialog } from "../../src/features/projects/AddProjectDialog";
import { ForgetProjectDialog } from "../../src/features/projects/ForgetProjectDialog";
import { NewWorktreeDialog } from "../../src/features/projects/NewWorktreeDialog";
import { EndSessionDialog } from "../../src/features/session/EndSessionDialog";
import { NewSessionDialog } from "../../src/features/session/NewSessionDialog";
import { RenameDialog } from "../../src/features/session/RenameDialog";
import { SideBySideAction } from "../../src/features/session/TerminalPanes";
import { SettingsDialog } from "../../src/features/settings/SettingsDialog";
import { ProjectSetupDialog } from "../../src/features/setup/ProjectSetupDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { LargeEditor } from "../../src/features/transcript/LargeEditor";
import { localeStore } from "../../src/i18n/localeStore";
import { isEmpty } from "../../src/platform/dialogStack";
import { pressEscape } from "../support/escape";
import { renderWithApi } from "../support/renderWithApi";

type Mock = ReturnType<typeof createMockApi>;
const PROJECT: Project = { id: projectId("d1-p1"), daemonId: daemonId("d1"), name: "project-11" };
const never = () => new Promise<never>(() => undefined);
const press = (name: string) => act(async () => fireEvent.press(screen.getByRole("button", { name })));

interface Case {
  name: string;
  testID: string;
  ui(dismiss: () => void): ReactElement;
  /** Starts a request that never answers, leaving the dialog busy. */
  busy?(mock: Mock): Promise<void>;
}

const cases: Case[] = [
  {
    name: "NewSessionDialog",
    testID: "new-session-dialog",
    ui: (dismiss) => <NewSessionDialog visible onDismiss={dismiss} onCreated={() => undefined} />,
    busy: async (mock) => {
      mock.api.orchestrator.createSession = never;
      await press("Start");
    },
  },
  {
    name: "NewWorktreeDialog",
    testID: "new-worktree-dialog",
    ui: (dismiss) => <NewWorktreeDialog project={PROJECT} onDismiss={dismiss} onCreated={() => undefined} />,
    busy: async (mock) => {
      mock.api.orchestrator.createWorktree = never;
      await act(async () => fireEvent.changeText(screen.getByTestId("worktree-branch-name"), "fix/login"));
      await act(async () => fireEvent.press(within(screen.getByTestId("new-worktree-dialog")).getByRole("button", { name: "Create" })));
    },
  },
  {
    name: "AddProjectDialog",
    testID: "add-project-dialog",
    ui: (dismiss) => <AddProjectDialog onDismiss={dismiss} onAdded={() => undefined} />,
    busy: async (mock) => {
      mock.api.orchestrator.addProjectByUrl = never;
      await act(async () => fireEvent.changeText(screen.getByTestId("add-project-url"), "https://github.com/o/r"));
      await press("Add");
    },
  },
  { name: "ProjectSetupDialog", testID: "project-setup-dialog", ui: (dismiss) => <ProjectSetupDialog project={PROJECT} locations={[]} onDismiss={dismiss} /> },
  {
    name: "RenameDialog",
    testID: "rename-session-dialog",
    ui: (dismiss) => <RenameDialog visible daemon={daemonId("d1")} session={sessionId("s9")} current="build" onDismiss={dismiss} onRenamed={() => undefined} />,
    busy: async (mock) => {
      mock.api.orchestrator.renameSession = never;
      await press("Rename worktree");
    },
  },
  {
    name: "EndSessionDialog",
    testID: "end-session-dialog",
    ui: (dismiss) => <EndSessionDialog visible daemon={daemonId("d1")} session={sessionId("s9")} name="build" onDismiss={dismiss} onEnded={() => undefined} />,
    busy: async (mock) => {
      mock.api.orchestrator.endSession = never;
      await press("End session");
    },
  },
  {
    name: "ForgetProjectDialog",
    testID: "forget-project-dialog",
    ui: (dismiss) => <ForgetProjectDialog project={PROJECT} onDismiss={dismiss} onForgotten={() => undefined} />,
    busy: async (mock) => {
      mock.api.orchestrator.forgetProject = never;
      await press("Forget");
    },
  },
  { name: "LargeEditor", testID: "large-editor", ui: (dismiss) => <LargeEditor initial="draft" onDone={() => undefined} onCancel={dismiss} /> },
  { name: "QuickSwitcher", testID: "quick-switcher", ui: (dismiss) => <QuickSwitcher visible onDismiss={dismiss} onOpen={() => undefined} /> },
  { name: "SettingsDialog", testID: "settings-dialog", ui: (dismiss) => <SettingsDialog visible onDismiss={dismiss} /> },
];

async function show(c: Case) {
  const dismiss = jest.fn();
  const mock = createMockApi();
  const { view } = renderWithApi(<SnapshotProvider>{c.ui(dismiss)}</SnapshotProvider>, mock);
  await view;
  await act(async () => {});
  return { dismiss, mock };
}

describe("Escape on every dialog", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
  });
  afterEach(() => jest.restoreAllMocks());

  it.each(cases)("$name closes on Escape as its Cancel would", async (c) => {
    const { dismiss } = await show(c);
    expect(screen.getByTestId(c.testID)).toBeTruthy();
    expect(await pressEscape()).toBe(true);
    expect(dismiss).toHaveBeenCalledTimes(1);
  });

  it.each(cases.filter((c) => c.busy))("$name stays open on Escape while busy", async (c) => {
    const { dismiss, mock } = await show(c);
    await c.busy!(mock);
    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    await pressEscape();
    expect(dismiss).not.toHaveBeenCalled();
    expect(screen.getByTestId(c.testID)).toBeTruthy();
  });

  it("closes the Side by side dialog on Escape", async () => {
    const other: Session = { id: sessionId("s2"), locationId: "l" as Session["locationId"], name: "other", kind: "terminal", state: "idle" };
    const { view } = renderWithApi(<SideBySideAction others={[other]} split={false} onPick={() => undefined} onClose={() => undefined} />);
    await view;
    await press("Side by side");
    expect(screen.getByTestId("terminal-split-dialog")).toBeTruthy();
    await pressEscape();
    expect(isEmpty()).toBe(true);
    // Paper's Dialog fades out before it unmounts.
    await waitFor(() => expect(screen.queryByTestId("terminal-split-dialog")).toBeNull());
  });
});
