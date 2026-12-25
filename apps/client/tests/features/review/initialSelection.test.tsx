// 2174 T031 (US9 scenarios 1-3, FR-030): the Changes view opens on its first file, with that file's
// diff; with no changes it says so and selects nothing; in a pane from 600 px the list and diff sit
// side by side, and a wide window whose pane is narrower beside the sidebar stacks them (Review A M1b F1).
import React from "react";
import { StyleSheet } from "react-native";
import { act, screen } from "@testing-library/react-native";
import type { Location, Project } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;

const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature", isDefault: false } as unknown as Location;

async function open(mock = createMockApi(), width = 1440, pane?: number) {
  dims.mockReturnValue({ width, height: 900, scale: 1, fontScale: 1 });
  const asked: string[] = [];
  const fileDiff = mock.api.orchestrator.fileDiff.bind(mock.api.orchestrator);
  mock.api.orchestrator.fileDiff = (d, p, l, file, o) => {
    asked.push(file.path);
    return fileDiff(d, p, l, file, o);
  };
  const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} {...(pane === undefined ? {} : { width: pane })} />, mock);
  await view;
  for (let i = 0; i < 4; i++) await act(async () => {});
  return { asked };
}

const selectedRows = () => screen.getAllByTestId("changed-file").filter((r) => r.props.accessibilityState?.selected);

describe("Changes view initial selection", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("selects the first file and shows its diff on open", async () => {
    const { asked } = await open();
    const rows = screen.getAllByTestId("changed-file");
    expect(rows[0]!.props.accessibilityState).toEqual(expect.objectContaining({ selected: true }));
    expect(selectedRows()).toHaveLength(1);
    expect(asked).toEqual(["docs/guide.md"]);
    expect(screen.getByLabelText("Diff of docs/guide.md")).toBeTruthy();
    expect(screen.queryByText("Select a file to see its diff.")).toBeNull();
  });

  it("says there are no changes and selects nothing", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.listChanges = async () => ({ base: { kind: "head" }, files: [], total: 0, omitted: 0 });
    const { asked } = await open(mock);
    expect(screen.getByText("No changes.")).toBeTruthy();
    expect(screen.queryAllByTestId("changed-file")).toHaveLength(0);
    expect(asked).toEqual([]);
  });

  it("lays the list and the diff side by side from 600 px", async () => {
    await open(createMockApi(), 600);
    expect(StyleSheet.flatten(screen.getByTestId("changes-body").props.style).flexDirection).toBe("row");
  });

  it("lays them side by side in a pane from 600 px", async () => {
    await open(createMockApi(), 1440, 600);
    expect(StyleSheet.flatten(screen.getByTestId("changes-body").props.style).flexDirection).toBe("row");
  });

  it("stacks them in a pane below 600 px, though the window is wide", async () => {
    await open(createMockApi(), 700, 352);
    expect(StyleSheet.flatten(screen.getByTestId("changes-body").props.style).flexDirection ?? "column").toBe("column");
  });

  it("stacks them below 600 px", async () => {
    await open(createMockApi(), 599);
    expect(StyleSheet.flatten(screen.getByTestId("changes-body").props.style).flexDirection ?? "column").toBe("column");
  });
});
