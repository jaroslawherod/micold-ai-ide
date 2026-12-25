// #2061 T078: pull request, checks and issue badges on worktrees in the sidebar; "PR status off" when
// the daemon has pull request status off (never "no PR"); a failed read translated; en and pl.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { ApiError, locationId, type LocationReviewRow, type ReviewReading } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { REVIEW_REFRESH_MS } from "../../../src/features/review/useReviewStatus";
import { Sidebar } from "../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { expandTree } from "../../support/sidebar";

jest.setTimeout(20_000);

async function sidebar(mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Sidebar />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  await act(async () => {});
  await expandTree();
  return mock;
}

const row = (id: string, review: LocationReviewRow): [ReturnType<typeof locationId>, LocationReviewRow] => [locationId(id), review];

describe("review status on worktrees (#2061 M4c2)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows a PR's number, state, checks, review and conflict, and a closed issue", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.reviewStatus = async (_d, project) => ({
      pullRequests: true,
      issues: true,
      rows: new Map(
        project === "d1-p1"
          ? [
              row("d1-p1-l2", { pullRequest: { number: 12, title: "Fix login", url: "https://github.com/o/r/pull/12", state: "open", checks: "failing", review: "changes_requested", conflict: true } }),
              row("d1-p1-l3", { issue: { number: 3, open: false } }),
              row("d1-p1-l4", {}),
            ]
          : [],
      ),
    });
    await sidebar(mock);
    const pr = screen.getByTestId("review-pr");
    expect(pr).toHaveTextContent("✗ PR #12 · open, checks failing, changes requested, merge conflict");
    expect(pr.props.accessibilityLabel).toBe("Pull request #12, open, checks failing, changes requested, merge conflict: Fix login");
    expect(screen.getByTestId("review-issue")).toHaveTextContent("issue #3 closed");
    expect(screen.queryByTestId("review-off")).toBeNull();
  });

  it("says PR status is off, not that there is no PR, while the daemon has it off", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.reviewStatus = async () => ({ pullRequests: false, issues: true, rows: new Map() });
    await sidebar(mock);
    const off = screen.getAllByTestId("review-off");
    expect(off.length).toBeGreaterThan(0);
    expect(off[0]).toHaveTextContent("PR status off");
    expect(screen.queryByTestId("review-pr")).toBeNull();
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(screen.getAllByTestId("review-off")[0]).toHaveTextContent("Status PR wyłączony");
  });

  it("translates a failed read", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.reviewStatus = () => Promise.reject(new ApiError("refused", "gh_missing"));
    await sidebar(mock);
    expect(screen.getAllByTestId("review-failed")[0]).toHaveTextContent("GitHub status unavailable: The daemon's machine has no GitHub CLI (gh) installed.");
  });

  it("keeps the badges through a passing failure, and stops reading after a refusal that would repeat", async () => {
    jest.useFakeTimers();
    try {
      const mock = createMockApi();
      const answers: (() => Promise<ReviewReading>)[] = [
        async () => ({ pullRequests: true, issues: false, rows: new Map([row("d1-p1-l2", { pullRequest: { number: 5, title: "T", url: "u", state: "draft", checks: "none", review: "none", conflict: false } })]) }),
        () => Promise.reject(new ApiError("refused", "timed_out")),
        () => Promise.reject(new ApiError("refused", "gh_missing")),
      ];
      let calls = 0;
      mock.api.orchestrator.reviewStatus = (_d, project) => {
        if (project !== "d1-p1") return Promise.reject(new ApiError("refused", "no_github_remote"));
        return answers[Math.min(calls++, answers.length - 1)]!();
      };
      await sidebar(mock);
      expect(screen.getByTestId("review-pr")).toHaveTextContent("PR #5 · draft");
      await act(async () => jest.advanceTimersByTime(REVIEW_REFRESH_MS));
      expect(screen.getByTestId("review-pr")).toHaveTextContent("PR #5 · draft");
      await act(async () => jest.advanceTimersByTime(REVIEW_REFRESH_MS));
      expect(calls).toBe(3);
      await act(async () => jest.advanceTimersByTime(REVIEW_REFRESH_MS * 3));
      expect(calls).toBe(3);
    } finally {
      jest.useRealTimers();
    }
  });
});

