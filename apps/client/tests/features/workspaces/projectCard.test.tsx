// #2277 T023 (US3, FR-013 to FR-015): a project's card has a titled group for each setting it has,
// shows the values stored before this feature unchanged, saves each group alone, and a group whose
// save fails says so in that group while the other groups keep their unsaved edits.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import en from "../../../src/i18n/en.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { checkRead } from "../../support/reads";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const APP = "remote:github.com/acme-org/app";
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));
const value = (label: string) => screen.getByLabelText(label).props.value as string;
const GROUPS = ["repository", "token", "git", "jira", "env", "placements"] as const;

async function stored() {
  const mock = createMockApi();
  await mock.api.orchestrator.updateProject(APP, {
    repositoryUrl: "https://github.com/acme-org/app",
    defaultBranch: "main",
    gitIdentity: { name: "Ada", email: "ada@example.org" },
    envAllowlist: ["NPM_TOKEN"],
    placements: [{ daemon: "d1", path: "/srv/app" }],
    jira: { connection: { site: "https://acme.atlassian.net", projectKey: "APP", email: "ada@example.org" }, baseUrl: null },
  });
  return mock;
}

describe("project card (#2277 M2)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("has one titled group per setting, inside the project's card named by the project", async () => {
    await openSettings(await stored());
    const card = within(screen.getByTestId(`orchestrator-project-${APP}`));
    expect(card.getByRole("header", { name: "app" })).toBeOnTheScreen();
    expect(card.getByText(APP)).toBeOnTheScreen();
    const titles = GROUPS.map((g) => within(screen.getByTestId(`project-group-${g}-${APP}`)).getAllByRole("header")[0]!.props.children);
    expect(titles).toEqual(["Repository and branch", "Token it uses", "Git author", "Jira", "Environment variables", "Placements"]);
  });

  it("shows the values stored before it unchanged (FR-015)", async () => {
    await openSettings(await stored());
    expect(value("Repository URL of app")).toBe("https://github.com/acme-org/app");
    expect(value("Default branch of app")).toBe("main");
    expect(value("Git author name for app")).toBe("Ada");
    expect(value("Git author email for app")).toBe("ada@example.org");
    expect(value("Jira site of app")).toBe("https://acme.atlassian.net");
    expect(within(screen.getByTestId(`project-group-env-${APP}`)).getByText("NPM_TOKEN")).toBeOnTheScreen();
    expect(within(screen.getByTestId(`project-group-placements-${APP}`)).getByText("d1 · /srv/app")).toBeOnTheScreen();
    expect(screen.getByTestId(`project-token-status-${APP}`)).toHaveTextContent("No token");
  });

  it("keeps a group's unsaved edits while the project card is collapsed", async () => {
    await openSettings(await stored());
    await type("Default branch of app", "develop");
    await press(screen.getByRole("button", { name: "Hide app" }));
    expect(screen.queryByLabelText("Default branch of app")).toBeNull();
    await press(screen.getByRole("button", { name: "Show app" }));
    expect(value("Default branch of app")).toBe("develop");
  });

  it("still lists the projects when the token list cannot be read", async () => {
    const mock = await stored();
    jest.spyOn(mock.api.orchestrator, "listGithubTokens").mockRejectedValue(new ApiError("unavailable"));
    await openSettings(mock);
    expect(screen.getByTestId(`orchestrator-project-${APP}`)).toBeOnTheScreen();
    expect(screen.getByTestId(`project-token-status-${APP}`)).toHaveTextContent("No token");
  });

  it("keeps a newer save when an older one answers last", async () => {
    const mock = await stored();
    await openSettings(mock);
    const real = mock.api.orchestrator.updateProject.bind(mock.api.orchestrator);
    // The Git author's save is answered with the state from before the repository's save.
    const before = await mock.api.orchestrator.listProjectRegistry();
    let answerGit: (() => void) | undefined;
    jest.spyOn(mock.api.orchestrator, "updateProject").mockImplementation(async (id, patch) => {
      if ("gitIdentity" in patch) {
        await real(id, patch);
        await new Promise<void>((resolve) => (answerGit = resolve));
        return before.map((p) => (p.identity === id ? { ...p, gitIdentity: patch.gitIdentity ?? null } : p));
      }
      return real(id, patch);
    });
    await type("Git author name for app", "Grace");
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Save git author for app" })));
    await type("Default branch of app", "develop");
    await press(screen.getByRole("button", { name: "Save repository of app" }));
    expect(value("Default branch of app")).toBe("develop");
    await act(async () => answerGit?.());
    await act(async () => {});
    // The older answer is dropped: the repository save's answer, which has both, stays.
    expect(value("Default branch of app")).toBe("develop");
    expect(screen.getByText("Git author: Grace <ada@example.org>")).toBeOnTheScreen();
  });

  it("saves each group alone", async () => {
    const mock = await stored();
    await openSettings(mock);
    const update = jest.spyOn(mock.api.orchestrator, "updateProject");
    await type("Git author name for app", "Grace");
    await press(screen.getByRole("button", { name: "Save git author for app" }));
    expect(update).toHaveBeenCalledTimes(1);
    expect(update).toHaveBeenLastCalledWith(APP, { gitIdentity: { name: "Grace", email: "ada@example.org" } });
    await type("Default branch of app", "develop");
    await press(screen.getByRole("button", { name: "Save repository of app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { repositoryUrl: "https://github.com/acme-org/app", defaultBranch: "develop" });
  });

  it("shows a failed save in its group and keeps the other groups' unsaved edits (FR-014)", async () => {
    const mock = await stored();
    await openSettings(mock);
    await type("Default branch of app", "develop");
    await type("Git author name for app", "Grace");
    await type("Jira project key of app", "NEW");
    jest.spyOn(mock.api.orchestrator, "updateProject").mockRejectedValueOnce(new ApiError("forbidden"));
    await press(screen.getByRole("button", { name: "Save repository of app" }));
    expect(screen.getByTestId(`project-group-repository-failure-${APP}`)).toBeOnTheScreen();
    expect(screen.queryByTestId(`project-group-git-failure-${APP}`)).toBeNull();
    expect(value("Default branch of app")).toBe("develop");
    expect(value("Git author name for app")).toBe("Grace");
    expect(value("Jira project key of app")).toBe("NEW");
    // The Git author group is not busy: it still saves.
    expect(screen.getByRole("button", { name: "Save git author for app" })).not.toBeDisabled();
  });
});

// #3109 (FR-007, FR-008): "no warnings" is said once they were read, never before.
it("shows an indicator while a project's warnings are read, why they could not be, and asks again when it is opened again", async () => {
  localeStore.getState().setLocale("en");
  await checkRead({ section: "projects", method: "listProjectWarnings", note: `project-warnings-${APP}`, name: "Warnings", ready: () => screen.queryByText(en["settings.project.repositories.noWarnings"]) });
});
