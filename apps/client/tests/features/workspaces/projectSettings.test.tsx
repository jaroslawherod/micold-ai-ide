// #2126 M8 T062, T064 (US8, FR-023, FR-026, FR-004): a project's configuration in Settings: its
// repository URL, default branch and Jira settings are shown as the registry stores them, edited
// and saved in a patch that leaves the git author (its own editor, #2261) as it is; a refused save (settings the daemon would not store, or a
// user without settings-write) changes nothing and says why. Every string in en and pl.
// #2277 M2 (FR-013, FR-014): repository and branch, and Jira, are groups of their own, each saved alone.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings } from "../../support/settings";
import { fieldsOf, patchOf } from "../../../src/features/workspaces/ProjectSettingsEditor";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));
const value = (label: string) => screen.getByLabelText(label).props.value as string;
const APP = "remote:github.com/acme-org/app";

describe("project configuration (#2126 M8)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows what the registry holds, including migrated Jira settings", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateProject(APP, {
      defaultBranch: "main",
      gitIdentity: { name: "Ada", email: "ada@example.org" },
      jira: { connection: { site: "https://acme.atlassian.net", projectKey: "APP", email: "ada@example.org" }, baseUrl: "https://jira.acme.test" },
    });
    await openSettings(mock);
    expect(value("Default branch of app")).toBe("main");
    // One git author field per project: #2261's editor, not a second copy in the configuration.
    expect(screen.getAllByLabelText("Git author name for app")).toHaveLength(1);
    expect(value("Git author name for app")).toBe("Ada");
    expect(value("Jira site of app")).toBe("https://acme.atlassian.net");
    expect(value("Jira project key of app")).toBe("APP");
    expect(value("Jira link base URL of app")).toBe("https://jira.acme.test");
  });

  it("saves the repository group and the Jira group each in its own patch, leaving the git author", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    const update = jest.spyOn(mock.api.orchestrator, "updateProject");
    const saveRepo = () => screen.getByRole("button", { name: "Save repository of app" });
    const saveJira = () => screen.getByRole("button", { name: "Save Jira settings of app" });
    expect(saveRepo()).toBeDisabled();
    expect(saveJira()).toBeDisabled();
    await type("Default branch of app", " develop ");
    await type("Jira site of app", "https://acme.atlassian.net/");
    await type("Jira project key of app", "APP");
    await type("Jira account email for app", "ada@example.org");
    await press(saveRepo());
    expect(update).toHaveBeenLastCalledWith(APP, { repositoryUrl: "", defaultBranch: "develop" });
    // The Jira group's unsaved edits survive the repository group's save.
    expect(value("Jira site of app")).toBe("https://acme.atlassian.net/");
    await press(saveJira());
    expect(update).toHaveBeenLastCalledWith(APP, {
      jira: { connection: { site: "https://acme.atlassian.net/", projectKey: "APP", email: "ada@example.org" }, baseUrl: null },
    });
    const [stored] = await mock.api.orchestrator.listProjectRegistry();
    expect(stored?.defaultBranch).toBe("develop");
    expect(stored?.jira).toEqual({ connection: { site: "https://acme.atlassian.net", projectKey: "APP", email: "ada@example.org" }, baseUrl: null });
    expect(value("Jira site of app")).toBe("https://acme.atlassian.net");
    expect(saveRepo()).toBeDisabled();
    expect(saveJira()).toBeDisabled();
  });

  it("says why a save is refused and keeps the stored values", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    await type("Jira link base URL of app", "http://jira.acme.test");
    await press(screen.getByRole("button", { name: "Save Jira settings of app" }));
    expect(screen.getByRole("alert")).toBeTruthy();
    const [stored] = await mock.api.orchestrator.listProjectRegistry();
    expect(stored?.jira).toBeNull();
  });

  it("tells a user without settings-write that the edit is forbidden (FR-004)", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.orchestrator, "updateProject").mockRejectedValue(new ApiError("forbidden"));
    await openSettings(mock);
    await type("Default branch of app", "develop");
    await press(screen.getByRole("button", { name: "Save repository of app" }));
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(value("Default branch of app")).toBe("develop");
  });

  it("saves no Jira settings when only other fields changed, so the daemons keep their own (review A F1)", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    const update = jest.spyOn(mock.api.orchestrator, "updateProject");
    await type("Default branch of app", "develop");
    await press(screen.getByRole("button", { name: "Save repository of app" }));
    expect(update).toHaveBeenCalledTimes(1);
    expect(update.mock.calls[0]?.[1]).not.toHaveProperty("jira");
    const [stored] = await mock.api.orchestrator.listProjectRegistry();
    expect(stored?.jira).toBeNull();
  });

  it("clears Jira settings only when the user cleared them, and never sends the git author", () => {
    const row = { identity: APP, name: "app", repositoryUrl: null, defaultBranch: null, gitIdentity: null, token: null, tokenChoice: "none" as const, envAllowlist: [], jira: null, defaultPrompt: null, defaultPromptMax: 8000, tracker: null, jiraTokenSaved: false, placements: [], repositories: [] };
    const blank = fieldsOf(row);
    expect(patchOf(blank, blank)).toEqual({ repositoryUrl: "", defaultBranch: "" });
    const held = fieldsOf({ ...row, jira: { connection: null, baseUrl: "https://jira.acme.test" } });
    expect(patchOf(blank, held)).toEqual({ repositoryUrl: "", defaultBranch: "", jira: { connection: null, baseUrl: null } });
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings(createMockApi());
    expect(screen.getByLabelText("Witryna Jira app")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Zapisz repozytorium projektu app" })).toBeTruthy();
  });
});
