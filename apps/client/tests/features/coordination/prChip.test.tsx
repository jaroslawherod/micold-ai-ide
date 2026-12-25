// #2778 M6 (T075): a child's PR chip and the coordinator's PR list from the mock's feed: number,
// repository, state and CI; `unknown` with its reason before a read; a link only when the record
// has a url; ready to close on the row; no control writes to GitHub (FR-079).
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { Linking } from "react-native";
import type { ChildRow, PrRow } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Desk } from "../../../src/features/coordination/desk/Desk";
import { loadPage } from "../../support/mockRouter";
import { coordinatorTabKey } from "../../../src/features/coordination/useCoordinatorTab";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1280, height: 900, scale: 1, fontScale: 1 }) }));

const PROJECT = "remote:github.com/acme-org/app";

async function mounted() {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
  window.localStorage.setItem(coordinatorTabKey(id), "children");
  loadPage({ id }, "/coordinator");
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Desk />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const child: ChildRow = {
    unit: "u1",
    coordinator: id,
    project: PROJECT,
    workspace: ["app"],
    state: "working",
    last_activity: 0,
    prs: [{ repository: "app", number: 12 }],
    ready_to_close: false,
  };
  const pr = (over: Partial<PrRow> = {}): PrRow => ({
    key: `${PROJECT}/app#12`,
    coordinator: id,
    project: PROJECT,
    repository: "app",
    number: 12,
    state: "open",
    ci: "unknown",
    ci_reason: "no_token",
    failing_checks: [],
    review: "none",
    units: ["u1"],
    ended: false,
    ...over,
  });
  const push = async (entities: ({ type: "child"; value: ChildRow } | { type: "pr"; value: PrRow })[]) => {
    await act(async () => {
      mock.control.pushBatch(entities.map((entity) => ({ kind: "upsert" as const, entity })));
    });
  };
  return { id, child, pr, push };
}

describe("the PR chip (#2778 M6)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows number, repository and unknown CI with its reason, and no link without a url", async () => {
    const { child, pr, push } = await mounted();
    await push([{ type: "child", value: child }, { type: "pr", value: pr() }]);
    expect(screen.getByTestId("child-pr-u1")).toHaveTextContent(/#12 · open · CI unknown$/);
    expect(screen.getByTestId("child-pr-u1").props.accessibilityLabel).toMatch(/\/app #12 · open · CI unknown/);
    expect(screen.getByTestId("coordinator-prs")).toHaveTextContent(/\/app/);
    expect(screen.getByTestId("coordinator-prs")).toHaveTextContent(/the project has no GitHub token/);
    expect(screen.getByTestId("pr-app-12").props.accessibilityRole).not.toBe("link");
    expect(screen.queryByTestId("child-ready-u1")).toBeNull();
  });

  it("links to GitHub when the record has a url, and the row shows ready to close after the merge", async () => {
    const { child, pr, push } = await mounted();
    const open = jest.spyOn(Linking, "openURL").mockResolvedValue(undefined);
    const url = "https://github.com/acme-org/app/pull/12";
    await push([
      { type: "child", value: { ...child, ready_to_close: true } },
      { type: "pr", value: pr({ state: "merged", ci: "passing", ci_reason: undefined, url }) },
    ]);
    expect(screen.getByTestId("child-pr-u1")).toHaveTextContent(/#12 · merged · CI passing$/);
    expect(screen.getByTestId("child-ready-u1")).toHaveTextContent("Ready to close");
    await act(async () => {
      fireEvent.press(screen.getByTestId("child-pr-u1"));
    });
    expect(open).toHaveBeenCalledWith(url);
    open.mockRestore();
  });
});
