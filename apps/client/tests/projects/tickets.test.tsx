// #2061 T083: a worktree from a Jira ticket in the New worktree dialog: the client names the branch
// from the ticket as the desktop does and creates it as a new branch; a search goes to Jira only when
// the listing was cut short; a Jira refusal is translated in Jira's words.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Sidebar } from "../../src/features/sidebar/Sidebar";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { SEARCH_PAUSE_MS } from "../../src/features/projects/IssuePicker";
import { matchTickets } from "../../src/features/projects/TicketPicker";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);

const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));

async function openTicketPicker(mock = createMockApi()) {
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
  await press(screen.getByRole("radio", { name: "From a Jira ticket" }));
  return { mock, created };
}

describe("a worktree from a Jira ticket (#2061 M4c3b)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("names the branch from the picked ticket, lets it be changed, and creates it as a new branch", async () => {
    const { created } = await openTicketPicker();
    const dialog = screen.getByTestId("new-worktree-dialog");
    expect(within(dialog).getByRole("button", { name: "Create" })).toBeDisabled();
    await act(async () => fireEvent.changeText(screen.getByTestId("worktree-ticket-search"), "login"));
    expect(screen.queryByRole("radio", { name: "ABC-12 Write the setup guide" })).toBeNull();
    await press(screen.getByRole("radio", { name: "ABC-7 Login fails on an empty password" }));
    expect(screen.getByTestId("worktree-branch-name").props.value).toBe("fix/abc-7_login-fails-on-an-empty-password");
    await act(async () => fireEvent.changeText(screen.getByTestId("worktree-branch-name"), "fix/abc-7_login"));
    await press(within(dialog).getByRole("button", { name: "Create" }));
    expect(created).toEqual([["fix/abc-7_login", "new"]]);
  });

  it("lists the tickets and creates from one right after the project's Jira settings are saved", async () => {
    const mock = createMockApi();
    const calls: string[] = [];
    const list = mock.api.orchestrator.listTickets;
    mock.api.orchestrator.listTickets = (d, p, search) => (calls.push("list"), list(d, p, search));
    await mock.api.orchestrator.updateProject("remote:github.com/acme-org/app", {
      jira: { connection: { site: "https://acme.atlassian.net", projectKey: "ABC", email: "ada@acme.test" }, baseUrl: null },
    });
    const { created } = await openTicketPicker(mock);
    // Nothing but the saved settings stands between the picker and its tickets: no worktree was made first.
    expect(calls).toEqual(["list"]);
    expect(created).toEqual([]);
    await press(screen.getByRole("radio", { name: "ABC-7 Login fails on an empty password" }));
    await press(within(screen.getByTestId("new-worktree-dialog")).getByRole("button", { name: "Create" }));
    expect(created).toEqual([["fix/abc-7_login-fails-on-an-empty-password", "new"]]);
  });

  it("clears the pick when the source changes between issue and ticket", async () => {
    await openTicketPicker();
    await press(screen.getByRole("radio", { name: "ABC-7 Login fails on an empty password" }));
    await press(screen.getByRole("radio", { name: "From a GitHub issue" }));
    expect(screen.queryByTestId("worktree-branch-name")).toBeNull();
    await press(screen.getByRole("radio", { name: "From a Jira ticket" }));
    expect(screen.queryByTestId("worktree-branch-name")).toBeNull();
  });

  it("asks Jira for a search after a pause when the listing was cut short", async () => {
    jest.useFakeTimers();
    try {
      const mock = createMockApi();
      const asked: (string | undefined)[] = [];
      mock.api.orchestrator.listTickets = async (_d, _p, search) => {
        asked.push(search);
        return search
          ? { tickets: [{ key: "ABC-900", number: 900, title: "Old flaky test", labels: [], author: "a", updatedAt: "" }], totalOpen: 1, complete: false }
          : { tickets: [{ key: "ABC-1", number: 1, title: "Recent", labels: [], author: "a", updatedAt: "" }], totalOpen: 1, complete: false };
      };
      await openTicketPicker(mock);
      await act(async () => fireEvent.changeText(screen.getByTestId("worktree-ticket-search"), "flaky"));
      expect(asked).toEqual([undefined]);
      await act(async () => jest.advanceTimersByTime(SEARCH_PAUSE_MS));
      expect(asked).toEqual([undefined, "flaky"]);
      expect(screen.getByRole("radio", { name: "ABC-900 Old flaky test" })).toBeTruthy();
    } finally {
      jest.useRealTimers();
    }
  });

  it("shows the daemon's Jira refusal in the user's language", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.listTickets = () => Promise.reject(new ApiError("refused", "not_connected"));
    await openTicketPicker(mock);
    expect(screen.getByRole("alert")).toHaveTextContent("This project has no Jira connection on its daemon.");
    await press(screen.getByTestId("new-worktree-cancel"));
    await act(async () => localeStore.getState().setLocale("pl"));
    await press(screen.getByRole("button", { name: "Nowy worktree w project-11" }));
    await press(screen.getByRole("radio", { name: "Z biletu Jira" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Ten projekt nie ma połączenia z Jirą na swoim demonie.");
  });
});

describe("matchTickets", () => {
  const rows = [
    { key: "ABC-42", number: 42, title: "Login crash", labels: [], author: "a", updatedAt: "" },
    { key: "ABC-4", number: 4, title: "Theme", labels: [], author: "a", updatedAt: "" },
  ];
  it("matches a title or a key case-insensitively", () => {
    expect(matchTickets(rows, "LOGIN").map((t) => t.key)).toEqual(["ABC-42"]);
    expect(matchTickets(rows, "abc-4").map((t) => t.key)).toEqual(["ABC-42", "ABC-4"]);
    expect(matchTickets(rows, "42").map((t) => t.key)).toEqual(["ABC-42"]);
    expect(matchTickets(rows, "").length).toBe(2);
  });
});
