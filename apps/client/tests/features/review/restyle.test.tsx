// #2381 M5.5: the Changes view on the primitives and theme A: the selected row, the diff's tints, the
// state banners, the empty state and one primary action.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type ChangeList, type ChangedFile, type FileDiff, type Location, type Project } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { localeStore } from "../../../src/i18n/localeStore";
import { colors, shape } from "../../../src/theme/tokens.generated";
import { renderWithApi } from "../../support/renderWithApi";

jest.setTimeout(20_000);

const c = colors.light;
const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature/2", isDefault: false } as unknown as Location;
const file: ChangedFile = { path: "a.ts", status: "modified", untracked: false, added: 1, removed: 1, binary: false, large: false };
const list = (files: ChangedFile[]): ChangeList => ({ base: { kind: "head" }, files, total: files.length, omitted: 0 });
const diff: FileDiff = {
  kind: "text",
  hunks: [{ oldStart: 1, oldLen: 1, newStart: 1, newLen: 1, section: "", lines: [{ kind: "removed", old: 1, text: "was" }, { kind: "added", new: 1, text: "is" }], oldNoNewline: false, newNoNewline: false }],
};

const flat = (testID: string) => StyleSheet.flatten(screen.getByTestId(testID).props.style as object) as Record<string, unknown>;
async function settle() {
  await act(async () => {});
  await act(async () => {});
}
async function press(testID: string) {
  await fireEvent.press(screen.getByTestId(testID));
  await settle();
}
async function open(answers: (ChangeList | ApiError)[]) {
  const mock = createMockApi();
  let at = 0;
  mock.api.orchestrator.listChanges = async () => {
    const next = answers[Math.min(at++, answers.length - 1)]!;
    if (next instanceof ApiError) throw next;
    return next;
  };
  mock.api.orchestrator.fileDiff = async () => diff;
  const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, mock);
  await view;
  await settle();
}

describe("The Changes view's look (#2381 M5.5)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("fills the selected row with primaryContainer, a row of at least 30 px", async () => {
    await open([list([file])]);
    expect(flat("changed-file")).toMatchObject({ backgroundColor: c.primaryContainer, borderRadius: shape.medium, minHeight: 30 });
  });

  it("tints the diff's lines with the diff roles", async () => {
    await open([list([file])]);
    expect(flat("diff-line-added").backgroundColor).toBe(c.diffAdded);
    expect(flat("diff-line-removed").backgroundColor).toBe(c.diffRemoved);
  });

  it("shows a list that cannot be read as an error banner", async () => {
    await open([new ApiError("daemon_unreachable")]);
    expect(flat("changes-failed").backgroundColor).toBe(c.errorContainer);
  });

  it("shows a stale list as a warning, still announced as an alert", async () => {
    await open([list([file]), new ApiError("daemon_unreachable")]);
    await press("changes-refresh");
    expect(flat("changes-stale").backgroundColor).toBe(c.warningContainer);
    expect(screen.getAllByRole("alert").length).toBeGreaterThan(0);
  });

  it("says what to do where nothing changed", async () => {
    await open([list([])]);
    expect(screen.getByText("No changes.")).toBeTruthy();
    expect(screen.getByText("Refresh to read the files again.")).toBeTruthy();
  });
});
