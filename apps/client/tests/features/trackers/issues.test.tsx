// #2061 T077: a worktree from a GitHub issue in the New worktree dialog: the client names the branch
// from the issue and creates it as a new branch; a search goes to GitHub only when the listing was
// cut short; a refusal is translated.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Sidebar } from "../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { SEARCH_PAUSE_MS, matchIssues } from "../../../src/features/trackers/IssuePicker";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { TRACKER_REFUSALS } from "../../support/trackerRefusals";

jest.setTimeout(20_000);

const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));

async function openIssuePicker(mock = createMockApi()) {
  const created: unknown[] = [];
  const real = mock.api.orchestrator.createWorktree;
  mock.api.orchestrator.createWorktree = (d, p, b, from) => {
    created.push([b, from]);
    return real(d, p, b, from);
  };
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Sidebar />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  await press(screen.getByRole("button", { name: "New worktree in project-11" }));
  await press(screen.getByRole("radio", { name: "From a GitHub issue" }));
  return { mock, created };
}

describe("a worktree from a GitHub issue (#2061 M4c2)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("names the branch from the picked issue, lets it be changed, and creates it as a new branch", async () => {
    const { created } = await openIssuePicker();
    const dialog = screen.getByTestId("new-worktree-dialog");
    expect(within(dialog).getByRole("button", { name: "Create" })).toBeDisabled();
    await act(async () => fireEvent.changeText(screen.getByTestId("worktree-issue-search"), "login"));
    expect(screen.queryByRole("radio", { name: "#41 Add a dark theme" })).toBeNull();
    await press(screen.getByRole("radio", { name: "#42 Login crashes on an empty password" }));
    expect(screen.getByTestId("worktree-branch-name").props.value).toBe("fix/42_login-crashes-on-an-empty-password");
    await act(async () => fireEvent.changeText(screen.getByTestId("worktree-branch-name"), "fix/42_login"));
    await press(within(dialog).getByRole("button", { name: "Create" }));
    expect(created).toEqual([["fix/42_login", "new"]]);
    await act(async () => {});
    expect(screen.getByTestId("new-session-dialog")).toBeTruthy();
  });

  it("asks GitHub for a search after a pause when the listing was cut short", async () => {
    jest.useFakeTimers();
    try {
      const mock = createMockApi();
      const asked: (string | undefined)[] = [];
      mock.api.orchestrator.listIssues = async (_d, _p, search) => {
        asked.push(search);
        return search
          ? { issues: [{ number: 900, title: "Old flaky test", labels: [], author: "a", updatedAt: "2026-01-01T00:00:00Z" }], totalOpen: 1, complete: false }
          : { issues: [{ number: 1, title: "Recent", labels: [], author: "a", updatedAt: "2026-11-01T00:00:00Z" }], totalOpen: 500, complete: false };
      };
      await openIssuePicker(mock);
      await act(async () => fireEvent.changeText(screen.getByTestId("worktree-issue-search"), "flaky"));
      expect(asked).toEqual([undefined]);
      await act(async () => jest.advanceTimersByTime(SEARCH_PAUSE_MS));
      expect(asked).toEqual([undefined, "flaky"]);
      expect(screen.getByRole("radio", { name: "#900 Old flaky test" })).toBeTruthy();
    } finally {
      jest.useRealTimers();
    }
  });

  it("shows the daemon's refusal in the user's language", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.listIssues = () => Promise.reject(new ApiError("refused", "not_signed_in"));
    await openIssuePicker(mock);
    expect(screen.getByRole("alert")).toHaveTextContent("The GitHub CLI on the daemon's machine is not signed in.");
    await press(screen.getByTestId("new-worktree-cancel"));
    await act(async () => localeStore.getState().setLocale("pl"));
    await press(screen.getByRole("button", { name: "Nowy worktree w project-11" }));
    await press(screen.getByRole("radio", { name: "Ze zgłoszenia GitHub" }));
    expect(screen.getByRole("alert")).toHaveTextContent("GitHub CLI na maszynie demona nie jest zalogowane.");
  });

  // #2341 T017 (FR-011): a project's tracker refuses the read, named by its *Issue tracker* setting.
  it.each(TRACKER_REFUSALS)("shows %s naming the project's Issue tracker setting", async (reason, en, pl) => {
    const mock = createMockApi();
    mock.api.orchestrator.listIssues = () => Promise.reject(new ApiError("refused", reason));
    await openIssuePicker(mock);
    expect(screen.getByRole("alert")).toHaveTextContent(en);
    await press(screen.getByTestId("new-worktree-cancel"));
    await act(async () => localeStore.getState().setLocale("pl"));
    await press(screen.getByRole("button", { name: "Nowy worktree w project-11" }));
    await press(screen.getByRole("radio", { name: "Ze zgłoszenia GitHub" }));
    expect(screen.getByRole("alert")).toHaveTextContent(pl);
  });
});

describe("matchIssues", () => {
  const rows = [
    { number: 42, title: "Login crash", labels: [], author: "a", updatedAt: "" },
    { number: 4, title: "Theme", labels: [], author: "a", updatedAt: "" },
  ];
  it("matches a title case-insensitively, or a number with or without #", () => {
    expect(matchIssues(rows, "LOGIN").map((i) => i.number)).toEqual([42]);
    expect(matchIssues(rows, "#4").map((i) => i.number)).toEqual([42, 4]);
    expect(matchIssues(rows, "42").map((i) => i.number)).toEqual([42]);
    expect(matchIssues(rows, "").length).toBe(2);
  });
});
