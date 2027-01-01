// #2126 T030 (US3, FR-005, SC-001): the orchestrator's project registry in Settings: each project
// shows its token, the user maps it to a named token or to none, and edits its placements; with no
// daemon connected. Every string in en and pl.
import React from "react";
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, daemonId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../../src/i18n/localeStore";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import * as page from "../../../src/platform/scrollTo";
import { OrchestratorProjects, ViewerProjectRepositories } from "../../../src/features/workspaces/OrchestratorProjects";
import { expectFailed, expectLoading, holdFirst } from "../../support/reads";
import { routerCalls } from "../../support/mockRouter";
import { renderWithApi } from "../../support/renderWithApi";
import { openPanels, openSettings as openSections } from "../../support/settings";

jest.setTimeout(20_000);
jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));
const APP = "remote:github.com/acme-org/app";
const D1 = daemonId("d1");

async function openSettings(mock = createMockApi()) {
  await mock.api.orchestrator.addGithubToken("a", "github_pat_a", null);
  await mock.api.orchestrator.addGithubToken("b", "github_pat_b", null);
  return openSections(mock);
}

describe("orchestrator project registry (#2126 M4)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("maps a project to a token, changes it and clears it", async () => {
    const mock = await openSettings();
    const update = jest.spyOn(mock.api.orchestrator, "updateProject");
    const row = () => screen.getByTestId(`project-token-status-${APP}`);
    expect(row()).toHaveTextContent(/No token/);
    await press(screen.getByRole("button", { name: "Use token a for app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { token: expect.stringMatching(/.+/) });
    expect(row()).toHaveTextContent(/Token: a/);
    expect(screen.getByTestId("orchestrator-token-a")).toHaveTextContent(/Used by: remote:github\.com\/acme-org\/app/);
    await press(screen.getByRole("button", { name: "Use token b for app" }));
    expect(row()).toHaveTextContent(/Token: b/);
    await press(screen.getByRole("button", { name: "No token for app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { token: null });
    expect(row()).toHaveTextContent(/No token/);
  });

  it("adds a project by its identity", async () => {
    await openSettings();
    await type("Project identity", "remote:github.com/acme-org/tool");
    await press(screen.getByRole("button", { name: "Add project" }));
    expect(screen.getByTestId("orchestrator-project-remote:github.com/acme-org/tool")).toHaveTextContent(/tool/);
    expect(screen.getByTestId("project-token-status-remote:github.com/acme-org/tool")).toHaveTextContent(/No token/);
    expect(screen.getByLabelText("Project identity").props.value).toBe("");
  });

  it("adds and removes a placement", async () => {
    await openSettings();
    await type("Daemon for app", "d1");
    await type("Path on d1 for app", "/srv/app");
    await press(screen.getByRole("button", { name: "Add placement for app" }));
    const row = screen.getByTestId(`orchestrator-project-${APP}`);
    expect(within(row).getByText("d1 · /srv/app")).toBeTruthy();
    await press(screen.getByRole("button", { name: "Remove placement d1 for app" }));
    expect(within(row).queryByText("d1 · /srv/app")).toBeNull();
  });

  it("brings the card of the project it was opened at into view, once it is listed", async () => {
    const scroll = jest.spyOn(page, "scrollToTestID");
    const focus = jest.spyOn(page, "focusTestID");
    await renderWithApi(
      <SnapshotProvider>
        <OrchestratorProjects tokens={[]} onTokens={() => {}} focus={APP} />
      </SnapshotProvider>,
      createMockApi(),
    ).view;
    expect(await screen.findByTestId(`orchestrator-project-${APP}`)).toBeTruthy();
    expect(scroll).toHaveBeenCalledTimes(1);
    expect(scroll).toHaveBeenCalledWith(`orchestrator-project-${APP}`, "start");
    expect(focus).toHaveBeenCalledWith(`orchestrator-project-${APP}-toggle`);
    scroll.mockRestore();
    focus.mockRestore();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    expect(screen.getByTestId(`project-token-status-${APP}`)).toHaveTextContent(/Brak tokenu/);
    expect(screen.getByRole("button", { name: "Użyj tokenu a dla app" })).toBeTruthy();
  });
});

// #3061 FR-019: what the flow is read from can change while the settings are open: the project's repositories and
// the saved token that reads them. The group reads again then, and only then.
describe("the flow is read again (#3061)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("when the project's token or repositories change, also from another window, and at no other save", async () => {
    const mock = createMockApi();
    const flow = jest.spyOn(mock.api.orchestrator, "getProjectFlow");
    await openSettings(mock);
    const readings = () => flow.mock.calls.filter(([project]) => project === APP).length;
    const readAgain = async (change: () => Promise<unknown>) => {
      const before = readings();
      await change();
      await act(async () => {});
      return readings() > before;
    };
    expect(readings()).toBe(1);

    expect(await readAgain(() => press(screen.getByRole("button", { name: "Use token a for app" })))).toBe(true);
    await press(screen.getByRole("button", { name: "Replace token a" }));
    await type("New value for a", "github_pat_new");
    expect(await readAgain(() => press(screen.getByRole("button", { name: "Save token a" })))).toBe(true);
    // Another window adds a repository: the feed tells it.
    expect(await readAgain(() => act(async () => void (await mock.api.orchestrator.addProjectRepository(APP, "https://github.com/acme-org/lib", "trunk"))))).toBe(true);
    expect(await readAgain(() => press(screen.getByRole("button", { name: "Make lib the harness" })))).toBe(true);

    await type("Variable name for app", "SECRET_PROBE");
    expect(await readAgain(() => press(screen.getByRole("button", { name: "Add variable to app" })))).toBe(false);
  });
});

// #2175 T107a (US13, FR-044, FR-045, FR-047, FR-048): a project's environment allowlist, the
// received-names view and the upgrade notice, in en and pl.
describe("environment allowlist (#2175)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("adds a name, trims it and removes it again", async () => {
    const mock = await openSettings();
    const update = jest.spyOn(mock.api.orchestrator, "updateProject");
    await type("Variable name for app", "  SECRET_PROBE ");
    await press(screen.getByRole("button", { name: "Add variable to app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { envAllowlist: ["SECRET_PROBE"] });
    const row = screen.getByTestId(`env-allowlist-app`);
    expect(within(row).getByText("SECRET_PROBE")).toBeTruthy();
    expect(screen.getByLabelText("Variable name for app").props.value).toBe("");
    await press(screen.getByRole("button", { name: "Remove SECRET_PROBE from app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { envAllowlist: [] });
    expect(within(screen.getByTestId(`env-allowlist-app`)).queryByText("SECRET_PROBE")).toBeNull();
  });

  it("shows the refusal of a reserved or malformed name in its own words and keeps the field", async () => {
    await openSettings();
    await type("Variable name for app", "GH_TOKEN");
    await press(screen.getByRole("button", { name: "Add variable to app" }));
    expect(screen.getByText(/set by the daemon or carries a credential/)).toBeTruthy();
    expect(screen.getByLabelText("Variable name for app").props.value).toBe("GH_TOKEN");
    await type("Variable name for app", "1BAD");
    await press(screen.getByRole("button", { name: "Add variable to app" }));
    expect(screen.getByText(/letters, digits and underscores/)).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    expect(screen.getByRole("button", { name: "Dodaj zmienną do app" })).toBeTruthy();
    await type("Nazwa zmiennej dla app", "GH_TOKEN");
    await press(screen.getByRole("button", { name: "Dodaj zmienną do app" }));
    expect(screen.getByText(/niesie poświadczenie/)).toBeTruthy();
  });
});

// #2277 T008 (US1, FR-003, FR-005 to FR-007): the list follows the sidebar: it reloads when the
// snapshot's projects change and every 5 s while open, says so with a retry when it cannot load
// (never "No projects yet."), marks a project placed nowhere and deletes it after a confirmation.
describe("the list follows the sidebar (#2277)", () => {
  // Fake timers: the 5 s poll never fires on its own, so a test that needs it advances the clock.
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.useFakeTimers();
  });
  afterEach(() => {
    cleanup();
    jest.useRealTimers();
  });
  const TOOL = "local:/srv/tool";
  const tick = (ms: number) => act(async () => jest.advanceTimersByTime(ms));
  /** Opens the sections and lets their loads settle, well short of the poll. */
  const open = async (opening: Promise<ReturnType<typeof createMockApi>>) => {
    const mock = await opening;
    for (let i = 0; i < 5; i++) await tick(10);
    return mock;
  };

  it("loads on mount and shows a project added in the sidebar, then drops it when forgotten", async () => {
    const mock = createMockApi();
    const load = jest.spyOn(mock.api.orchestrator, "listProjectRegistry");
    await open(openSettings(mock));
    expect(load).toHaveBeenCalled();
    await act(async () => mock.api.orchestrator.addProject(D1, "/srv/tool"));
    await act(async () => {});
    expect(screen.getByTestId(`orchestrator-project-${TOOL}`)).toHaveTextContent(/tool/);
    const snap = await mock.api.orchestrator.getSnapshot();
    const tool = snap.projects.find((p) => p.identity === TOOL)!;
    await act(async () => mock.api.orchestrator.forgetProject(D1, tool.id));
    await act(async () => {});
    expect(screen.queryByTestId(`orchestrator-project-${TOOL}`)).toBeNull();
  });

  it("reloads every 5 s while open", async () => {
    const mock = await open(openSettings());
    const other = "remote:github.com/acme-org/other";
    await mock.api.orchestrator.updateProject(other, { defaultBranch: "main" });
    expect(screen.queryByTestId(`orchestrator-project-${other}`)).toBeNull();
    await tick(5_000);
    expect(screen.getByTestId(`orchestrator-project-${other}`)).toBeTruthy();
  });

  it("loads again when it is opened again", async () => {
    const mock = await open(openSettings());
    const other = "remote:github.com/acme-org/other";
    await act(async () => screen.unmount());
    await mock.api.orchestrator.updateProject(other, { defaultBranch: "main" });
    await open(openSections(mock));
    expect(screen.getByTestId(`orchestrator-project-${other}`)).toBeTruthy();
  });

  // #3109 (FR-007, FR-009).
  it("does not check while hidden, reads at once on a return and keeps what was typed", async () => {
    const mock = createMockApi();
    const load = jest.spyOn(mock.api.orchestrator, "listProjectRegistry");
    const { show } = await openPanels("projects", mock);
    expect(load).toHaveBeenCalledTimes(1);
    await tick(5_000);
    expect(load).toHaveBeenCalledTimes(2);
    await type("Daemon for app", "d1");
    await show("account");
    const other = "remote:github.com/acme-org/other";
    await mock.api.orchestrator.updateProject(other, { defaultBranch: "main" });
    await tick(20_000);
    expect(load).toHaveBeenCalledTimes(2);
    await show("projects");
    expect(load).toHaveBeenCalledTimes(3);
    expect(screen.getByTestId(`orchestrator-project-${other}`)).toBeTruthy();
    expect(screen.getByLabelText("Daemon for app").props.value).toBe("d1");
    await tick(5_000);
    expect(load).toHaveBeenCalledTimes(4);
  });

  it("sends one first read, however often it is left and opened before the answer, which lands while hidden", async () => {
    const mock = createMockApi();
    const list = await mock.api.orchestrator.listProjectRegistry();
    let answer!: () => void;
    const load = jest.spyOn(mock.api.orchestrator, "listProjectRegistry").mockReturnValueOnce(new Promise((resolve) => (answer = () => resolve(list))));
    const { show } = await openPanels("projects", mock);
    await tick(12_000);
    await show("account");
    await show("projects");
    await show("account");
    expect(load).toHaveBeenCalledTimes(1);
    await act(async () => answer());
    expect(screen.getByTestId(`orchestrator-project-${APP}`, { includeHiddenElements: true })).toBeTruthy();
  });

  it("drops a read under way when the sidebar's projects change, hidden too, and reads anew on the return", async () => {
    const mock = createMockApi();
    const list = await mock.api.orchestrator.listProjectRegistry();
    let answer!: () => void;
    const load = jest.spyOn(mock.api.orchestrator, "listProjectRegistry").mockReturnValueOnce(new Promise((resolve) => (answer = () => resolve(list))));
    const { show } = await openPanels("projects", mock);
    await show("account");
    await act(async () => mock.api.orchestrator.addProject(D1, "/srv/tool"));
    await act(async () => {});
    expect(load).toHaveBeenCalledTimes(1);
    await show("projects");
    expect(load).toHaveBeenCalledTimes(2);
    await act(async () => answer());
    expect(screen.getByTestId(`orchestrator-project-${TOOL}`)).toBeTruthy();
  });

  it("keeps the list and its unsaved edits when one reload fails, and says so inline", async () => {
    const mock = await open(openSettings());
    await type("Daemon for app", "d1");
    jest.spyOn(mock.api.orchestrator, "listProjectRegistry").mockRejectedValueOnce(new ApiError("internal"));
    await tick(5_000);
    expect(screen.getByTestId(`orchestrator-project-${APP}`)).toBeTruthy();
    expect(screen.getByLabelText("Daemon for app").props.value).toBe("d1");
    expect(within(screen.getByTestId("orchestrator-projects-load-failed")).getByRole("alert")).toBeTruthy();
    await tick(5_000);
    expect(screen.queryByTestId("orchestrator-projects-load-failed")).toBeNull();
  });

  it("closes a refused confirmation and reloads, so a retry asks again with fresh credentials", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.orchestrator, "deleteProject").mockRejectedValueOnce(new ApiError("refused", "credentials_changed"));
    const load = jest.spyOn(mock.api.orchestrator, "listProjectRegistry");
    const creds = jest.spyOn(mock.api.orchestrator, "listUpstreamCredentials");
    await open(openSettings(mock));
    await press(screen.getByRole("button", { name: "Delete app" }));
    const loads = load.mock.calls.length;
    await press(screen.getByRole("button", { name: "Delete project" }));
    expect(screen.queryByTestId(`orchestrator-project-delete-confirm-${APP}`)).toBeNull();
    expect(load.mock.calls.length).toBeGreaterThan(loads);
    const asked = creds.mock.calls.length;
    await press(screen.getByRole("button", { name: "Delete app" }));
    expect(creds.mock.calls.length).toBeGreaterThan(asked);
    await press(screen.getByRole("button", { name: "Delete project" }));
    expect(screen.queryByTestId(`orchestrator-project-${APP}`)).toBeNull();
  });

  it("says the list could not load and offers a retry, never the empty message", async () => {
    const mock = createMockApi();
    const load = jest.spyOn(mock.api.orchestrator, "listProjectRegistry").mockRejectedValue(new ApiError("internal"));
    await open(openSettings(mock));
    expect(within(screen.getByTestId("orchestrator-projects-load-failed")).getByRole("alert")).toBeTruthy();
    expect(screen.queryByText("No projects yet.")).toBeNull();
    load.mockRestore();
    await press(screen.getByRole("button", { name: "Retry loading projects" }));
    expect(screen.queryByTestId("orchestrator-projects-load-failed")).toBeNull();
    expect(screen.getByTestId(`orchestrator-project-${APP}`)).toBeTruthy();
  });

  it("marks a project placed nowhere and deletes it after a confirmation naming its credentials", async () => {
    const mock = createMockApi();
    const auth = { header: "Authorization", scheme: "Bearer" };
    await mock.api.orchestrator.addUpstreamCredential({ name: "sole", url: "https://mcp.example.com/mcp", auth, value: "v1" });
    await mock.api.orchestrator.mapProjectUpstreams(APP, ["sole"]);
    const remove = jest.spyOn(mock.api.orchestrator, "deleteProject");
    await open(openSettings(mock));
    expect(screen.getByTestId(`orchestrator-project-nowhere-${APP}`)).toHaveTextContent(/Placed nowhere/);
    await press(screen.getByRole("button", { name: "Delete app" }));
    const confirm = screen.getByTestId(`orchestrator-project-delete-confirm-${APP}`);
    expect(confirm).toHaveTextContent(/only it uses go with it: sole/);
    await press(within(confirm).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId(`orchestrator-project-delete-confirm-${APP}`)).toBeNull();
    expect(remove).not.toHaveBeenCalled();
    await press(screen.getByRole("button", { name: "Delete app" }));
    await press(screen.getByRole("button", { name: "Delete project" }));
    expect(remove).toHaveBeenCalledWith(APP, ["sole"]);
    expect(screen.queryByTestId(`orchestrator-project-${APP}`)).toBeNull();
  });

  it("lists one entry per identity", async () => {
    const mock = createMockApi();
    const list = await mock.api.orchestrator.listProjectRegistry();
    jest.spyOn(mock.api.orchestrator, "listProjectRegistry").mockResolvedValue([...list, ...list]);
    await open(openSettings(mock));
    expect(screen.getAllByTestId(`orchestrator-project-${APP}`)).toHaveLength(1);
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open(openSettings());
    expect(screen.getByTestId(`orchestrator-project-nowhere-${APP}`)).toHaveTextContent(/Nigdzie nie umieszczony/);
    expect(screen.getByRole("button", { name: "Usuń app" })).toBeTruthy();
  });
});

// #3109 (FR-007, FR-008).
describe("the wait for the project list", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows an indicator until the first answer, and none after", async () => {
    const mock = createMockApi();
    const read = holdFirst(mock, "listProjectRegistry");
    await openPanels("projects", mock);
    expect(screen.getByTestId("orchestrator-projects-loading")).toBe(screen.getByRole("progressbar", { name: "Loading Projects…" }));
    expect(screen.queryByText("No projects yet.")).toBeNull();
    await read.answer();
    expect(screen.queryByTestId("orchestrator-projects-loading")).toBeNull();
    expect(screen.getByTestId(`orchestrator-project-${APP}`)).toBeTruthy();
  });

  it("gives way to the reason with its retry", async () => {
    const mock = createMockApi();
    const read = holdFirst(mock, "listProjectRegistry");
    await openPanels("projects", mock);
    await read.fail();
    expect(screen.queryByTestId("orchestrator-projects-loading")).toBeNull();
    expect(screen.getByRole("button", { name: "Retry loading projects" })).toBeTruthy();
  });

  describe("of a viewer", () => {
    const NOTE = "settings-viewer-projects";
    const TOOL = "local:/srv/tool";
    async function openViewer(mock = createMockApi()) {
      mock.control.setRole("viewer");
      await renderWithApi(
        <SnapshotProvider>
          <ViewerProjectRepositories />
        </SnapshotProvider>,
        mock,
      ).view;
      await act(async () => {});
      return mock;
    }

    it("leads to a project's token use, by a link after its repositories", async () => {
      await openViewer();
      const card = screen.getByTestId(`project-group-repositories-${APP}`);
      const link = within(card).getByTestId(`project-token-use-${APP}`);
      const order = within(card)
        .getAllByTestId(new RegExp(`^(project-repositories|project-token-use)`))
        .map((n) => n.props.testID as string);
      expect(order[order.length - 1]).toBe(`project-token-use-${APP}`);
      await press(link);
      expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/token-use", params: { of: "project", id: APP } });
    });

    it("shows an indicator, then the projects", async () => {
      const mock = createMockApi();
      const list = await mock.api.orchestrator.listProjectRegistry();
      const answers: (() => void)[] = [];
      jest.spyOn(mock.api.orchestrator, "listProjectRegistry").mockImplementation(() => new Promise((resolve) => answers.push(() => resolve(list))));
      await openViewer(mock);
      expectLoading(NOTE, "Projects");
      expect(screen.queryByText("No projects yet.")).toBeNull();
      await act(async () => answers.forEach((answer) => answer()));
      expect(screen.queryByTestId(`${NOTE}-loading`)).toBeNull();
      expect(screen.getByTestId(`project-group-repositories-${APP}`)).toBeTruthy();
    });

    it("asks again on Retry for the projects and for a project's warnings: the page has no tab to open again", async () => {
      const mock = createMockApi();
      const list = jest.spyOn(mock.api.orchestrator, "listProjectRegistry").mockRejectedValue(new ApiError("timeout"));
      const warnings = holdFirst(mock, "listProjectWarnings");
      const retry = (name: string) => press(screen.getByRole("button", { name: `Retry loading ${name}` }));
      await openViewer(mock);
      expectFailed(NOTE, "Projects");
      list.mockRestore();
      await retry("Projects");
      expect(screen.queryByTestId(`${NOTE}-failed`)).toBeNull();
      await warnings.fail();
      expect(screen.getAllByText(/Warnings unavailable: /)).toHaveLength(1);
      await retry("Warnings");
      expect(screen.queryByText(/Warnings unavailable: /)).toBeNull();
      expect(screen.queryByRole("button", { name: /Retry/ })).toBeNull();
    });

    it("says why they could not be read, and that there are none", async () => {
      const mock = createMockApi();
      const load = jest.spyOn(mock.api.orchestrator, "listProjectRegistry").mockRejectedValue(new ApiError("timeout"));
      await openViewer(mock);
      expectFailed(NOTE, "Projects");
      expect(screen.queryByText("No projects yet.")).toBeNull();
      await cleanup();
      load.mockResolvedValue([]);
      await openViewer(mock);
      expect(screen.queryByTestId(`${NOTE}-failed`)).toBeNull();
      expect(screen.getByText("No projects yet.")).toBeTruthy();
    });

    it("keeps the list while it is read again for a project that was added", async () => {
      const mock = await openViewer();
      const read = holdFirst(mock, "listProjectRegistry");
      await act(async () => mock.control.setRole("owner"));
      await act(async () => mock.api.orchestrator.addProject(D1, "/srv/tool"));
      await act(async () => {});
      expect(read.calls()).toBe(1);
      expect(screen.getByTestId(`project-group-repositories-${APP}`)).toBeTruthy();
      expect(screen.queryByTestId(`${NOTE}-loading`)).toBeNull();
      await read.answer();
      expect(screen.getByTestId(`project-group-repositories-${TOOL}`)).toBeTruthy();
      expect(screen.getByTestId(`project-group-repositories-${APP}`)).toBeTruthy();
    });
  });
});
