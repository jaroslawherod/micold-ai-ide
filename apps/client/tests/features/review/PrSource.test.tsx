// #2061 M5f2 T139, T140: a pull request as the Changes view's source over the mock API. The mock's
// worktree `d1-p1-l2` has pull request #101 (`reviewStatus`); its files are the worktree's tracked ones.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type Location, type PrFileDiff, type Project } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../../src/features/review/ChangesView";
import { changesErrorKey } from "../../../src/features/review/useChanges";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.setTimeout(20_000);

type Mock = ReturnType<typeof createMockApi>;
const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature/2", isDefault: false } as unknown as Location;
const root = { id: "d1-p1-l1", projectId: "d1-p1", name: "main", branch: "main", isDefault: true } as unknown as Location;

async function settle() {
  await act(async () => {});
  await act(async () => {});
}
async function open(mock: Mock = createMockApi(), location = worktree) {
  const { view } = renderWithApi(<ChangesView project={project} location={location} onClose={jest.fn()} />, mock);
  await view;
  await settle();
  return mock;
}
async function press(testID: string) {
  await fireEvent.press(screen.getByTestId(testID));
  await settle();
}
const rowNames = () => screen.getAllByTestId("changed-file").map((r) => String(r.props.accessibilityLabel).split(",")[0]);

describe("A pull request in the Changes view (#2061 M5f2)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("offers no switch where the location has no pull request", async () => {
    await open(createMockApi(), root);
    expect(screen.queryByTestId("changes-source")).toBeNull();
    expect(screen.getAllByTestId("changed-file")).toHaveLength(1);
  });

  it("starts on the working tree and switches to the pull request's files", async () => {
    const mock = createMockApi();
    const listPrChanges = jest.spyOn(mock.api.orchestrator, "listPrChanges");
    await open(mock);
    expect(screen.getByTestId("changes-source-worktree")).toHaveTextContent("Working tree");
    expect(screen.getByTestId("changes-source-pr")).toHaveTextContent("Pull request #101");
    expect(screen.getAllByTestId("changed-file")).toHaveLength(6);
    expect(listPrChanges).not.toHaveBeenCalled();

    await press("changes-source-pr");
    expect(listPrChanges).toHaveBeenCalledWith("d1", "d1-p1", 101);
    expect(rowNames()).not.toContain("docs/guide.md");
    expect(screen.getAllByTestId("changed-file")).toHaveLength(5);
    // The branch and base describe the working tree: the pull request's header names it instead.
    expect(screen.queryByTestId("changes-base")).toBeNull();
    expect(screen.getByTestId("changes-pr-title")).toHaveTextContent(/^Pull request #101: /);
  });

  it("reads a file's diff of the pull request and names the head commit it was read at", async () => {
    const mock = createMockApi();
    const prFileDiff = jest.spyOn(mock.api.orchestrator, "prFileDiff");
    const fileDiff = jest.spyOn(mock.api.orchestrator, "fileDiff");
    await open(mock);
    // The working tree opened on its first file (2174 FR-030); from here on only the PR is read.
    fileDiff.mockClear();
    await press("changes-source-pr");
    await fireEvent.press(screen.getAllByTestId("changed-file").find((r) => String(r.props.accessibilityLabel).startsWith("src/app.ts"))!);
    await settle();
    expect(prFileDiff).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", 101, "src/app.ts", undefined);
    expect(fileDiff).not.toHaveBeenCalled();
    expect(screen.getAllByTestId("diff-line-added").length).toBeGreaterThan(0);
    expect(screen.getByTestId("changes-pr-head")).toHaveTextContent("Diff read at commit abababa");
  });

  it("switching back starts the working tree afresh, on its first file", async () => {
    await open();
    await press("changes-source-pr");
    await fireEvent.press(screen.getAllByTestId("changed-file")[0]!);
    await settle();
    await press("changes-source-worktree");
    expect(screen.getAllByTestId("changed-file")).toHaveLength(6);
    expect(screen.getByTestId("changes-diff").props.accessibilityLabel).toBe("Diff of docs/guide.md");
    expect(screen.queryByTestId("changes-pr-head")).toBeNull();
    expect(screen.getByTestId("changes-base")).toHaveTextContent("compared with main");
  });

  it("drops the pull request's answer once the user switched back", async () => {
    const mock = createMockApi();
    let answer: (() => void) | undefined;
    const real = mock.api.orchestrator.listPrChanges.bind(mock.api.orchestrator);
    mock.api.orchestrator.listPrChanges = (...args) => new Promise((resolve) => (answer = () => void real(...args).then(resolve)));
    await open(mock);
    await press("changes-source-pr");
    await press("changes-source-worktree");
    await act(async () => answer!());
    await settle();
    expect(screen.getAllByTestId("changed-file")).toHaveLength(6);
  });

  it("goes back to the working tree once the location's row has no pull request", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.reviewStatus.bind(mock.api.orchestrator);
    let gone = false;
    mock.api.orchestrator.reviewStatus = async (...args) => (gone ? { pullRequests: true, issues: true, rows: new Map() } : real(...args));
    await open(mock);
    await press("changes-source-pr");
    expect(screen.getAllByTestId("changed-file")).toHaveLength(5);
    gone = true;
    await press("changes-refresh");
    expect(screen.queryByTestId("changes-source")).toBeNull();
    expect(screen.getAllByTestId("changed-file")).toHaveLength(6);
  });

  it("goes back to the working tree once the row's pull request is another one", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.reviewStatus.bind(mock.api.orchestrator);
    let renumbered = false;
    mock.api.orchestrator.reviewStatus = async (...args) => {
      const reading = await real(...args);
      if (!renumbered) return reading;
      const row = reading.rows.get(worktree.id as never)!;
      return { ...reading, rows: new Map([[worktree.id as never, { ...row, pullRequest: { ...row.pullRequest!, number: 102 } }]]) };
    };
    await open(mock);
    await press("changes-source-pr");
    expect(screen.getAllByTestId("changed-file")).toHaveLength(5);
    renumbered = true;
    await press("changes-refresh");
    expect(screen.getByTestId("changes-source-pr")).toHaveTextContent("Pull request #102");
    expect(screen.getByTestId("changes-source-pr").props.accessibilityState).toMatchObject({ checked: false });
    expect(screen.getAllByTestId("changed-file")).toHaveLength(6);
  });

  it("says pull request status is off when the daemon refuses the read", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.listPrChanges = () => Promise.reject(new ApiError("refused", "github_disabled"));
    await open(mock);
    await press("changes-source-pr");
    expect(within(screen.getByTestId("changes-failed")).getByText("Changes could not be read: pull request status is turned off on this daemon.")).toBeTruthy();
  });

  it("asks for a reload when the pull request moved while its diff was read", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.prFileDiff = (): Promise<PrFileDiff> => Promise.reject(new ApiError("refused", "pr_moved"));
    await open(mock);
    await press("changes-source-pr");
    await fireEvent.press(screen.getAllByTestId("changed-file")[0]!);
    await settle();
    expect(screen.getByText(/The pull request was updated while its changes were loading/)).toBeTruthy();
  });

  it("words the pull request refusals of a read", () => {
    expect(changesErrorKey(new ApiError("refused", "github_disabled"), true)).toBe("changes.reason.prOff");
    expect(changesErrorKey(new ApiError("refused", "github_disabled"))).toBe("refusal.githubDisabled");
    expect(changesErrorKey(new ApiError("refused", "not_in_pr"), true)).toBe("refusal.notInPr");
    expect(changesErrorKey(new ApiError("refused", "pr_too_large"), true)).toBe("refusal.prTooLarge");
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    expect(screen.getByTestId("changes-source-worktree")).toHaveTextContent("Drzewo robocze");
    expect(screen.getByTestId("changes-source-pr")).toHaveTextContent("Pull request #101");
    await press("changes-source-pr");
    expect(screen.getByTestId("changes-pr-title")).toHaveTextContent(/^Pull request #101: /);
  });
});
