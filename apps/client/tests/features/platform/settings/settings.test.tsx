// #2061 T102: the settings dialog: switches saved per daemon, "PR status off", the save refusal
// (`io_failed`), the Jira token (one way) and the label mapping that names an issue's branch.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { ApiError, daemonId, projectId } from "@micold/protocol";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";
import { checkRead, expectFailed, expectLoading, holdFirst } from "../../../support/reads";
import { openPanels, openSettings } from "../../../support/settings";

jest.setTimeout(20_000);
const flip = (el: Parameters<typeof fireEvent>[0], value: boolean) => act(async () => fireEvent(el, "valueChange", value));
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));


describe("settings (#2061 M5d)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("saves a flipped switch on its daemon and shows the answer", async () => {
    const mock = await openSettings();
    const jira = screen.getAllByRole("switch", { name: "Jira" })[0]!;
    expect(jira.props.accessibilityState?.checked ?? jira.props.value).toBeFalsy();
    await flip(jira, true);
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).jira).toBe(true);
    expect(screen.getByText("Jira tokens")).toBeTruthy();
  });

  it("turns pull request status off on its daemon", async () => {
    const mock = await openSettings();
    await flip(screen.getAllByRole("switch", { name: /^Pull request status\./ })[0]!, false);
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).pullRequests).toBe(false);
    expect(screen.getByTestId("settings-pr-off")).toHaveTextContent("PR status off");
  });

  it("says what pull request status reads and sends", async () => {
    await openSettings();
    expect(screen.getAllByText(/Sends the repository name, branch names and the project's GitHub token/).length).toBeGreaterThan(0);
  });

  it("shows PR status off while the daemon has it off", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { pullRequests: false });
    await openSettings(mock);
    expect(screen.getByTestId("settings-pr-off")).toHaveTextContent("PR status off");
  });

  it("says why a save was refused and leaves the switch where it was", async () => {
    const mock = createMockApi();
    mock.control.failSettingsSave(true);
    await openSettings(mock);
    await flip(screen.getAllByRole("switch", { name: "Jira" })[0]!, true);
    expect(screen.getByRole("alert")).toHaveTextContent("Not saved: The daemon refused: a file operation failed.");
    expect((await mock.api.orchestrator.getSettings(daemonId("d1"))).jira).toBe(false);
  });

  it("saves a Jira token without keeping it in the field, and removes it", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { jira: true });
    await openSettings(mock);
    const field = screen.getAllByLabelText(/^Jira API token for /)[0]!;
    await act(async () => fireEvent.changeText(field, "ATATT3x"));
    await press(screen.getAllByRole("button", { name: /^Save Jira token for / })[0]!);
    expect(await mock.api.orchestrator.getJiraToken(daemonId("d1"), projectId("d1-p1"))).toBe(true);
    expect(screen.getAllByLabelText(/^Jira API token for /)[0]!.props.value).toBe("");
    expect(screen.getAllByText("A token is saved").length).toBeGreaterThan(0);
    await press(screen.getAllByRole("button", { name: /^Remove Jira token for / })[0]!);
    expect(await mock.api.orchestrator.getJiraToken(daemonId("d1"), projectId("d1-p1"))).toBe(false);
  });

  it("edits the label mapping, refuses a repeated label before sending, and names a worktree branch from it", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    await press(screen.getAllByRole("button", { name: "Add label" })[0]!);
    const save = () => screen.getAllByRole("button", { name: "Save label mapping" })[0]!;
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Label 4")[0]!, "Bug"));
    expect(screen.getByTestId("settings-labels-problem")).toHaveTextContent("A label may appear once.");
    expect(save()).toBeDisabled();
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Label 4")[0]!, "question"));
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Type 4")[0]!, "docs"));
    await press(save());
    expect(await mock.api.orchestrator.getLabelMapping(daemonId("d1"))).toContainEqual({ label: "question", type: "docs" });
  });

  it("types an issue's branch by the daemon's own mapping", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.setLabelMapping(daemonId("d1"), [{ label: "bug", type: "chore" }]);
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
    await press(within(screen.getByTestId("new-worktree-dialog")).getByRole("radio", { name: /Login crashes on an empty password/ }));
    expect(screen.getByTestId("worktree-branch-name").props.value).toBe("chore/42_login-crashes-on-an-empty-password");
  });
  it("keeps the label mapping and says why when saving it is refused (io_failed)", async () => {
    const mock = createMockApi();
    mock.control.failSettingsSave(true);
    await openSettings(mock);
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Type 1")[0]!, "chore"));
    await press(screen.getAllByRole("button", { name: "Save label mapping" })[0]!);
    expect(screen.getAllByRole("alert").some((a) => /file operation failed/.test(JSON.stringify(a.props.children)))).toBe(true);
    expect(screen.getAllByLabelText("Type 1")[0]!.props.value).toBe("chore");
    expect(await mock.api.orchestrator.getLabelMapping(daemonId("d1"))).toContainEqual({ label: "bug", type: "fix" });
  });

  it("says why the daemon refused a mapping (invalid_mapping)", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    jest.spyOn(mock.api.orchestrator, "setLabelMapping").mockRejectedValue(new ApiError("refused", "invalid_mapping"));
    await press(screen.getAllByRole("button", { name: "Add label" })[0]!);
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("Label 4")[0]!, "question"));
    await press(screen.getAllByRole("button", { name: "Save label mapping" })[0]!);
    expect(screen.getAllByText(/or a type is unknown/).length).toBeGreaterThan(0);
  });

  it("says why a Jira token was refused and keeps what was typed", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { jira: true });
    await openSettings(mock);
    jest.spyOn(mock.api.orchestrator, "setJiraToken").mockRejectedValueOnce(new ApiError("refused", "invalid_token"));
    await act(async () => fireEvent.changeText(screen.getAllByLabelText(/^Jira API token for /)[0]!, "ATATT3x"));
    await press(screen.getAllByRole("button", { name: /^Save Jira token for / })[0]!);
    expect(screen.getAllByText("The token is empty or has spaces in it.").length).toBeGreaterThan(0);
    expect(screen.getAllByLabelText(/^Jira API token for /)[0]!.props.value).toBe("ATATT3x");
    jest.spyOn(mock.api.orchestrator, "setJiraToken").mockRejectedValueOnce(new ApiError("refused", "io_failed"));
    await press(screen.getAllByRole("button", { name: /^Save Jira token for / })[0]!);
    expect(screen.getAllByLabelText(/^Jira API token for /)[0]!.props.value).toBe("ATATT3x");
  });

  it("switches the GitHub tokens opt-in and saves the token without keeping it in the field, then removes it", async () => {
    const mock = await openSettings();
    const d1 = daemonId("d1");
    expect(await mock.api.orchestrator.getGithubTokens(d1)).toEqual({ enabled: false, saved: false });
    await flip(screen.getAllByRole("switch", { name: "Use the stored GitHub token for git and gh" })[0]!, true);
    expect(await mock.api.orchestrator.getGithubTokens(d1)).toEqual({ enabled: true, saved: false });
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("GitHub token")[0]!, "github_pat_x"));
    await press(screen.getAllByRole("button", { name: "Save GitHub token" })[0]!);
    expect(await mock.api.orchestrator.getGithubTokens(d1)).toEqual({ enabled: true, saved: true });
    expect(screen.getAllByLabelText("GitHub token")[0]!.props.value).toBe("");
    expect(screen.getAllByText("A token is saved").length).toBeGreaterThan(0);
    expect(JSON.stringify(screen.toJSON())).not.toContain("github_pat_x");
    await press(screen.getAllByRole("button", { name: "Remove GitHub token" })[0]!);
    expect(await mock.api.orchestrator.getGithubTokens(d1)).toEqual({ enabled: true, saved: false });
  });

  it("says why a GitHub token or the opt-in was refused and keeps what was typed", async () => {
    const mock = await openSettings();
    jest.spyOn(mock.api.orchestrator, "setGithubToken").mockRejectedValueOnce(new ApiError("refused", "invalid_token"));
    await act(async () => fireEvent.changeText(screen.getAllByLabelText("GitHub token")[0]!, "two words"));
    await press(screen.getAllByRole("button", { name: "Save GitHub token" })[0]!);
    expect(screen.getAllByText("The token is empty or has spaces in it.").length).toBeGreaterThan(0);
    expect(screen.getAllByLabelText("GitHub token")[0]!.props.value).toBe("two words");
    mock.control.failSettingsSave(true);
    await flip(screen.getAllByRole("switch", { name: "Use the stored GitHub token for git and gh" })[0]!, true);
    expect(screen.getAllByText("The daemon refused: a file operation failed.").length).toBeGreaterThan(0);
    expect(await mock.api.orchestrator.getGithubTokens(daemonId("d1"))).toEqual({ enabled: false, saved: false });
  });

  it("says so when the GitHub token state cannot be read", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.orchestrator, "getGithubTokens").mockRejectedValue(new ApiError("refused", "io_failed"));
    await openSettings(mock);
    expect(screen.getByTestId("settings-github-d1-failed")).toHaveTextContent(/GitHub token unavailable: The daemon refused: a file operation failed\.$/);
  });

  it("says so when a Jira token cannot be read", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { jira: true });
    jest.spyOn(mock.api.orchestrator, "getJiraToken").mockRejectedValue(new ApiError("refused", "io_failed"));
    await openSettings(mock);
    expect(screen.getAllByTestId(/^settings-jira-.*-failed$/)[0]).toHaveTextContent(/Jira API token for .+ unavailable: The daemon refused: a file operation failed\.$/);
  });

  it("re-derives an issue's branch when the mapping arrives late, unless the name was edited", async () => {
    const run = async (edit: boolean) => {
      const mock = createMockApi();
      await mock.api.orchestrator.setLabelMapping(daemonId("d1"), [{ label: "bug", type: "chore" }]);
      const real = mock.api.orchestrator.getLabelMapping.bind(mock.api.orchestrator);
      let release!: () => void;
      const gate = new Promise<void>((r) => (release = r));
      jest.spyOn(mock.api.orchestrator, "getLabelMapping").mockImplementation(async (d) => (await gate, real(d)));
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
      await press(within(screen.getByTestId("new-worktree-dialog")).getByRole("radio", { name: /Login crashes on an empty password/ }));
      expect(screen.getByTestId("worktree-branch-name").props.value).toBe("fix/42_login-crashes-on-an-empty-password");
      if (edit) await act(async () => fireEvent.changeText(screen.getByTestId("worktree-branch-name"), "mine"));
      release();
      await act(async () => {});
      return screen.getByTestId("worktree-branch-name").props.value;
    };
    expect(await run(false)).toBe("chore/42_login-crashes-on-an-empty-password");
    expect(await run(true)).toBe("mine");
  });
});

// #3109 (FR-007, FR-008).
describe("the wait for a daemon's own settings and its failure", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("show in place of the label mapping", async () => {
    const first = () => within(screen.getByTestId("settings-integrations-d1"));
    await checkRead({ section: "integrations", method: "getLabelMapping", note: "settings-labels-d1", name: "Branch type from issue label", ready: () => first().queryByRole("button", { name: "Save label mapping" }) });
  });

  it("show in place of the state of a Jira token, whose field stays with what was typed", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { jira: true });
    const read = holdFirst(mock, "getJiraToken");
    const { show } = await openPanels("integrations", mock);
    const [id, name] = [projectId("d1-p1"), screen.getAllByLabelText(/^Jira API token for /)[0]!.props.accessibilityLabel as string];
    expectLoading(`settings-jira-${id}`, name);
    await act(async () => fireEvent.changeText(screen.getByLabelText(name), "typed"));
    await read.fail();
    expectFailed(`settings-jira-${id}`, name);
    const asked = read.calls();
    await show("account");
    await show("integrations");
    expect(read.calls()).toBe(asked + 1);
    expect(screen.queryByTestId(/^settings-jira-.*-(loading|failed)$/)).toBeNull();
    expect(screen.getByLabelText(name).props.value).toBe("typed");
  });

  it("show in place of the GitHub token's switch", async () => {
    const ready = () => within(screen.getByTestId("settings-github-tokens-d1")).queryByRole("switch");
    await checkRead({ section: "tokens", method: "getGithubTokens", note: "settings-github-d1", name: "GitHub token", ready });
  });
});
