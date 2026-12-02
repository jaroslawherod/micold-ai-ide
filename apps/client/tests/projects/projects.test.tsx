// #2061 T069, T070: adding and forgetting a project, creating a worktree on a new or an existing
// branch and starting a session in it, and a worktree's state in the sidebar; en and pl.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import {
  ApiError,
  daemonId,
  locationId,
  type Project,
  type SessionId,
} from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { NewSessionDialog } from "../../src/features/session/NewSessionDialog";
import { Sidebar } from "../../src/features/sidebar/Sidebar";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { matchBranches } from "../../src/features/projects/NewWorktreeDialog";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

async function sidebar(mock = createMockApi()) {
  const opened: SessionId[] = [];
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Sidebar onOpenSession={(id) => opened.push(id)} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, opened };
}

// The whole mock fixture (60 sessions) renders in each test: a cold run passes the 5 s default.
jest.setTimeout(20_000);

const press = (el: Parameters<typeof fireEvent.press>[0]) =>
  act(async () => fireEvent.press(el));

describe("projects in the sidebar (#2061 M4b)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  afterEach(() => localeStore.getState().setLocale("en"));

  it("adds a project by path and lists it; a refusal is translated and keeps the form", async () => {
    await sidebar();
    await press(screen.getByRole("button", { name: "Add project" }));
    const dialog = screen.getByTestId("add-project-dialog");
    expect(within(dialog).getByRole("button", { name: "Add" })).toBeDisabled();
    await press(screen.getByRole("radio", { name: "Path on the daemon" }));
    await act(async () =>
      fireEvent.changeText(
        screen.getByTestId("add-project-path"),
        "/home/u/not-a-repo",
      ),
    );
    await press(within(dialog).getByRole("button", { name: "Add" }));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "That folder is not the root of a git repository.",
    );
    await act(async () =>
      fireEvent.changeText(
        screen.getByTestId("add-project-path"),
        "relative/app",
      ),
    );
    await press(within(dialog).getByRole("button", { name: "Add" }));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Give an absolute path, without “..”.",
    );
    await act(async () =>
      fireEvent.changeText(
        screen.getByTestId("add-project-path"),
        "/home/u/src/shop",
      ),
    );
    await press(within(dialog).getByRole("button", { name: "Add" }));
    expect(screen.queryByTestId("add-project-dialog")).toBeNull();
    expect(
      screen.getAllByTestId("project-header").map((h) => h.props.children),
    ).toContain("shop");
  });

  it("adds a project by GitHub URL by default; a bad URL is translated and keeps the form (#2081)", async () => {
    await sidebar();
    await press(screen.getByRole("button", { name: "Add project" }));
    const dialog = screen.getByTestId("add-project-dialog");
    expect(screen.getByRole("radio", { name: "GitHub URL" })).toBeChecked();
    expect(within(dialog).getByRole("button", { name: "Add" })).toBeDisabled();
    await act(async () =>
      fireEvent.changeText(
        screen.getByTestId("add-project-url"),
        "https://gitlab.com/o/r",
      ),
    );
    await press(within(dialog).getByRole("button", { name: "Add" }));
    expect(screen.getByRole("alert")).toHaveTextContent(
      /^Give a GitHub repository URL/,
    );
    // The path form is kept beside it, with its own value.
    await press(screen.getByRole("radio", { name: "Path on the daemon" }));
    expect(screen.getByTestId("add-project-path").props.value).toBe("");
    await press(screen.getByRole("radio", { name: "GitHub URL" }));
    expect(screen.getByTestId("add-project-url").props.value).toBe(
      "https://gitlab.com/o/r",
    );
    await act(async () =>
      fireEvent.changeText(
        screen.getByTestId("add-project-url"),
        "  https://github.com/o/shop  ",
      ),
    );
    await press(within(dialog).getByRole("button", { name: "Add" }));
    expect(screen.queryByTestId("add-project-dialog")).toBeNull();
    expect(
      screen.getAllByTestId("project-header").map((h) => h.props.children),
    ).toContain("shop");
    expect(screen.getByTestId("clone-status")).toHaveTextContent(
      "Cloning o/shop…",
    );
  });

  it("shows a daemon without a clone root in Polish", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.addProjectByUrl = () =>
      Promise.reject(new ApiError("refused", "no_clone_root"));
    localeStore.getState().setLocale("pl");
    await sidebar(mock);
    await press(screen.getByRole("button", { name: "Dodaj projekt" }));
    await act(async () =>
      fireEvent.changeText(
        screen.getByTestId("add-project-url"),
        "https://github.com/o/r",
      ),
    );
    await press(
      within(screen.getByTestId("add-project-dialog")).getByRole("button", {
        name: "Dodaj",
      }),
    );
    expect(screen.getByRole("alert")).toHaveTextContent(
      /^Ten demon nie ma folderu do klonowania\./,
    );
  });

  it("shows a cloning row without project actions, then the ready project (#2081 US2)", async () => {
    const { mock } = await sidebar();
    const id = await act(() =>
      mock.api.orchestrator.addProjectByUrl(
        daemonId("d1"),
        "https://github.com/o/app",
      ),
    );
    expect(screen.getByTestId("clone-status")).toHaveTextContent(
      "Cloning o/app…",
    );
    expect(
      screen.queryByRole("button", { name: "New worktree in app" }),
    ).toBeNull();
    expect(
      screen.queryByRole("button", { name: "Retry cloning app" }),
    ).toBeNull();
    expect(
      screen.getByRole("button", { name: "Remove project app" }),
    ).toBeTruthy();
    await act(async () => mock.control.finishClone(id));
    expect(screen.queryByTestId("clone-status")).toBeNull();
    expect(
      screen.getByRole("button", { name: "New worktree in app" }),
    ).toBeTruthy();
  });

  it("shows a failed clone with its reason, retries it and removes it (#2081 US2)", async () => {
    const { mock } = await sidebar();
    const id = await act(() =>
      mock.api.orchestrator.addProjectByUrl(
        daemonId("d1"),
        "https://github.com/o/no-access",
      ),
    );
    expect(screen.getByTestId("clone-status")).toHaveTextContent(
      "Could not clone o/no-access: the repository does not exist or the daemon has no access to it.",
    );
    const retry = jest
      .spyOn(mock.api.orchestrator, "addProjectByUrl")
      .mockRejectedValueOnce(new ApiError("refused", "no_clone_root"));
    await press(
      screen.getByRole("button", { name: "Retry cloning no-access" }),
    );
    expect(retry).toHaveBeenCalledWith("d1", "https://github.com/o/no-access");
    expect(screen.getAllByRole("alert").at(-1)).toHaveTextContent(
      /^This daemon has no folder to clone into\./,
    );
    await act(async () => mock.control.finishClone(id, "disk_full"));
    expect(screen.getByTestId("clone-status")).toHaveTextContent(
      "Could not clone o/no-access: the daemon's disk is full.",
    );
    await press(
      screen.getByRole("button", { name: "Remove project no-access" }),
    );
    expect(screen.getByTestId("forget-project-dialog")).toHaveTextContent(
      /its clone folder is deleted/,
    );
    await press(
      within(screen.getByTestId("forget-project-dialog")).getByRole("button", {
        name: "Forget",
      }),
    );
    expect(screen.queryByTestId("clone-status")).toBeNull();
  });

  it("clears a Retry refusal once the clone leaves failed, and gives an unknown reason the generic text (#2081)", async () => {
    const { mock } = await sidebar();
    const id = await act(() =>
      mock.api.orchestrator.addProjectByUrl(
        daemonId("d1"),
        "https://github.com/o/no-access",
      ),
    );
    jest
      .spyOn(mock.api.orchestrator, "addProjectByUrl")
      .mockRejectedValueOnce(new ApiError("refused", "no_clone_root"));
    await press(
      screen.getByRole("button", { name: "Retry cloning no-access" }),
    );
    expect(
      screen.getByText(/^This daemon has no folder to clone into\./),
    ).toBeTruthy();
    const project = { id, daemonId: daemonId("d1"), name: "no-access" };
    await act(async () =>
      mock.control.pushChange({
        kind: "upsert",
        entity: {
          type: "project",
          value: {
            ...project,
            clone: { state: "cloning", repo: "o/no-access" },
          },
        },
      }),
    );
    expect(
      screen.queryByText(/^This daemon has no folder to clone into\./),
    ).toBeNull();
    const bogus = {
      state: "failed",
      repo: "o/no-access",
      reason: "bogus",
    } as unknown as NonNullable<Project["clone"]>;
    await act(async () =>
      mock.control.pushChange({
        kind: "upsert",
        entity: { type: "project", value: { ...project, clone: bogus } },
      }),
    );
    expect(screen.getByTestId("clone-status")).toHaveTextContent(
      "Could not clone o/no-access: git failed.",
    );
  });

  it("never swaps a picked daemon that went offline for another", async () => {
    const { mock } = await sidebar();
    await press(screen.getByRole("button", { name: "Add project" }));
    await press(screen.getByRole("radio", { name: "build-box" }));
    await act(async () =>
      mock.control.pushChange({
        kind: "daemon-status",
        daemonId: daemonId("d2"),
        status: "offline",
      }),
    );
    expect(
      screen.getByText(
        "The daemon you picked is offline. Pick another, or cancel.",
      ),
    ).toBeTruthy();
    expect(
      within(screen.getByTestId("add-project-dialog")).getByRole("button", {
        name: "Add",
      }),
    ).toBeDisabled();
    await press(screen.getByRole("radio", { name: "workstation" }));
    expect(
      screen.queryByText(
        "The daemon you picked is offline. Pick another, or cancel.",
      ),
    ).toBeNull();
  });

  it("forgets a project after a confirmation that says its sessions stop and files stay", async () => {
    await sidebar();
    await press(
      screen.getByRole("button", { name: "Forget project project-11" }),
    );
    const dialog = screen.getByTestId("forget-project-dialog");
    expect(dialog).toHaveTextContent(
      /project-11 leaves the list. Its running sessions stop. No files on disk are removed./,
    );
    await press(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(
      screen.getAllByTestId("project-header").map((h) => h.props.children),
    ).toContain("project-11");
    await press(
      screen.getByRole("button", { name: "Forget project project-11" }),
    );
    await press(
      within(screen.getByTestId("forget-project-dialog")).getByRole("button", {
        name: "Forget",
      }),
    );
    expect(screen.queryByTestId("forget-project-dialog")).toBeNull();
    expect(
      screen.getAllByTestId("project-header").map((h) => h.props.children),
    ).not.toContain("project-11");
  });

  it("creates a worktree on a new branch, then offers a session in it", async () => {
    const { opened } = await sidebar();
    await press(
      screen.getByRole("button", { name: "New worktree in project-11" }),
    );
    const dialog = screen.getByTestId("new-worktree-dialog");
    expect(
      within(dialog).getByRole("button", { name: "Create" }),
    ).toBeDisabled();
    await act(async () =>
      fireEvent.changeText(
        screen.getByTestId("worktree-branch-name"),
        "fix/login",
      ),
    );
    await press(within(dialog).getByRole("button", { name: "Create" }));
    expect(screen.queryByTestId("new-worktree-dialog")).toBeNull();
    const session = screen.getByTestId("new-session-dialog");
    expect(
      within(session).getByRole("radio", { name: "project-11 / fix-login" })
        .props.accessibilityState,
    ).toMatchObject({ checked: true });
    await press(within(session).getByRole("button", { name: "Start" }));
    expect(opened).toHaveLength(1);
  });

  it("creates a worktree on an existing branch found by typeahead; a checked-out one cannot be picked", async () => {
    const mock = createMockApi();
    const calls: unknown[] = [];
    const real = mock.api.orchestrator.createWorktree;
    mock.api.orchestrator.createWorktree = (d, p, b, from) => {
      calls.push([b, from]);
      return real(d, p, b, from);
    };
    await sidebar(mock);
    await press(
      screen.getByRole("button", { name: "New worktree in project-11" }),
    );
    await press(screen.getByRole("radio", { name: "Existing branch" }));
    expect(
      screen.getByRole("radio", { name: "main, checked out elsewhere" }),
    ).toBeDisabled();
    await act(async () =>
      fireEvent.changeText(screen.getByTestId("worktree-branch-search"), "rel"),
    );
    expect(screen.queryByRole("radio", { name: "develop" })).toBeNull();
    await press(screen.getByRole("radio", { name: "origin/release" }));
    await press(
      within(screen.getByTestId("new-worktree-dialog")).getByRole("button", {
        name: "Create",
      }),
    );
    expect(calls).toEqual([["release", { remote: "origin" }]]);
    await act(async () => {});
    expect(screen.getByTestId("new-session-dialog")).toBeTruthy();
  });

  it("unpicks a branch the typeahead hides, and says when the branches could not be listed", async () => {
    const mock = createMockApi();
    await sidebar(mock);
    await press(
      screen.getByRole("button", { name: "New worktree in project-11" }),
    );
    await press(screen.getByRole("radio", { name: "Existing branch" }));
    await press(screen.getByRole("radio", { name: "develop" }));
    const create = within(screen.getByTestId("new-worktree-dialog")).getByRole(
      "button",
      { name: "Create" },
    );
    expect(create).not.toBeDisabled();
    await act(async () =>
      fireEvent.changeText(screen.getByTestId("worktree-branch-search"), "rel"),
    );
    expect(
      within(screen.getByTestId("new-worktree-dialog")).getByRole("button", {
        name: "Create",
      }),
    ).toBeDisabled();
    await press(screen.getByTestId("new-worktree-cancel"));
    mock.api.orchestrator.listBranches = () =>
      Promise.reject(new ApiError("timeout"));
    await press(
      screen.getByRole("button", { name: "New worktree in project-11" }),
    );
    await press(screen.getByRole("radio", { name: "Existing branch" }));
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.queryByText("No branch matches.")).toBeNull();
  });

  it("waits for a preselected worktree the feed has not shown yet, instead of starting elsewhere", async () => {
    const { view } = renderWithApi(
      <SnapshotProvider>
        <NewSessionDialog
          visible
          locationId={locationId("d1-p1#not-yet")}
          onDismiss={() => undefined}
          onCreated={() => undefined}
        />
      </SnapshotProvider>,
    );
    await view;
    await act(async () => {});
    expect(
      screen.getByText("Waiting for the new worktree to appear…"),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
  });

  it("never moves a checked location to another daemon when its own goes offline", async () => {
    const mock = createMockApi();
    const { view } = renderWithApi(
      <SnapshotProvider>
        <NewSessionDialog
          visible
          locationId={locationId("d1-p1-l2")}
          onDismiss={() => undefined}
          onCreated={() => undefined}
        />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    await act(async () =>
      mock.control.pushChange({
        kind: "daemon-status",
        daemonId: daemonId("d1"),
        status: "offline",
      }),
    );
    expect(
      screen.getByText(
        "The location you picked is not reachable now. Pick another, or cancel.",
      ),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
  });

  it("shows a worktree's state beside its name, and in its label", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const l = snap.locations.find((x) => x.id === locationId("d1-p1-l2"))!;
    mock.control.pushChange({
      kind: "upsert",
      entity: { type: "location", value: { ...l, status: "missing" } },
    });
    await sidebar(mock);
    expect(screen.getByTestId("location-status")).toHaveTextContent(
      "⚠ folder missing",
    );
    expect(
      screen.getByRole("button", {
        name: "feature-2, branch feature/2, folder missing",
      }),
    ).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await sidebar();
    expect(screen.getByRole("button", { name: "Dodaj projekt" })).toBeTruthy();
    await press(
      screen.getByRole("button", { name: "Zapomnij projekt project-11" }),
    );
    expect(screen.getByTestId("forget-project-dialog")).toHaveTextContent(
      /Jego uruchomione sesje zostaną zatrzymane/,
    );
    await press(screen.getByRole("button", { name: "Anuluj" }));
    await press(
      screen.getByRole("button", { name: "Nowy worktree w project-11" }),
    );
    expect(
      screen.getByRole("radio", { name: "Istniejąca gałąź" }),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Utwórz" })).toBeTruthy();
  });
});

describe("matchBranches", () => {
  it("matches remote and local names case-insensitively, and caps the list", () => {
    const rows = [
      { name: "Main", blocked: true },
      { name: "x", remote: "origin", blocked: false },
      ...Array.from({ length: 30 }, (_, i) => ({
        name: `b${i}`,
        blocked: false,
      })),
    ];
    expect(matchBranches(rows, "main")).toEqual([rows[0]]);
    expect(matchBranches(rows, "origin/")).toEqual([rows[1]]);
    expect(matchBranches(rows, "")).toHaveLength(20);
  });
});
