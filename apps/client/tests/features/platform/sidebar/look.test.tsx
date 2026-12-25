// The sidebar against the design rules (#2381 M5.1; R-DENS-1/2, R-LIST-1): rows are at least 30 px
// and its text buttons are compact. Behaviour is covered by the other sidebar tests.
import React from "react";
import { AccessibilityInfo, StyleSheet } from "react-native";
import { act, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { BUTTON_HEIGHT_COMPACT } from "../../../../src/ui/AppButton";
import { LIST_ROW_MIN_HEIGHT } from "../../../../src/ui/AppListRow";
import { COMPACT_TARGET } from "../../../../src/ui/IconAction";
import { renderWithApi } from "../../../support/renderWithApi";

const styleOf = (testID: string) => StyleSheet.flatten(screen.getAllByTestId(testID)[0]!.props.style);

/** The size an icon button ends up with: Paper puts it on a surface around the pressable. */
function widthOf(testID: string): unknown {
  type Node = { props: { style?: unknown }; parent: Node | null };
  for (let n: Node | null = screen.getAllByTestId(testID)[0] as unknown as Node; n; n = n.parent) {
    const width = (StyleSheet.flatten(n.props.style as object) as { width?: unknown } | undefined)?.width;
    if (width !== undefined) return width;
  }
  return undefined;
}

async function sidebar() {
  const mock = createMockApi();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Sidebar />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
}

describe("sidebar look", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
  });
  afterEach(() => jest.restoreAllMocks());

  it("keeps attention rows at the list row height", async () => {
    await sidebar();
    expect(styleOf("attention-row").minHeight).toBe(LIST_ROW_MIN_HEIGHT);
  });

  it("uses compact icon buttons in the tree's rows", async () => {
    await sidebar();
    for (const id of ["new-worktree-action", "project-actions", "location-new-session"]) expect(widthOf(id)).toBe(COMPACT_TARGET);
  });

  it("marks each level with its badge", async () => {
    await sidebar();
    for (const level of ["daemon", "project", "worktree"]) expect(screen.getAllByTestId(`level-badge-${level}`, { includeHiddenElements: true }).length).toBeGreaterThan(0);
  });

  it("ends the tree with the level legend", async () => {
    await sidebar();
    expect(screen.getByTestId("sidebar-legend")).toHaveTextContent("D daemon · P project · W worktree · rows under W are sessions");
  });

  it("uses compact buttons for Add project and New coordinator", async () => {
    await sidebar();
    expect(styleOf("add-project-action").minHeight).toBe(BUTTON_HEIGHT_COMPACT);
    expect(styleOf("new-coordinator-action").minHeight).toBe(BUTTON_HEIGHT_COMPACT);
  });
});
