// 2174 T064 (US4 scenario 1, FR-013, research R6): the Settings page lists the sections Account,
// Appearance, Integrations and Tokens; each daemon's settings read once; Appearance holds the language and the theme; Account the
// identity and Sign out. #2277 M2 (FR-008, research R8): a back control. #3109 (FR-001 to FR-005): real tabs,
// one section at a time, the address as the selection, unsaved text kept in every opened tab.
import React, { useState } from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { ApiError, daemonId } from "@micold/protocol";
import { SETTINGS_SECTIONS, SettingsPage, sectionOf, type SettingsSectionId } from "../../../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { preferences } from "../../../../src/platform/preferences";
import { routerCalls } from "../../../support/mockRouter";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.setTimeout(20_000);

const SWITCH_NAMES = {
  integrations: ["Pull request status", "GitHub issues", "Jira"],
} as const;

/** The page over an address of its own, as the route gives it: a pick changes the address. */
function Addressed({ section, onSection, onBack }: { section: SettingsSectionId | undefined; onSection: jest.Mock; onBack: jest.Mock }) {
  const [at, setAt] = useState(section);
  onSection.mockImplementation(setAt);
  return <SettingsPage section={at} onSection={onSection} onBack={onBack} />;
}

async function open(section: SettingsSectionId | undefined, mock = createMockApi(), onSection = jest.fn(), onBack = jest.fn()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Addressed section={section} onSection={onSection} onBack={onBack} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, onSection, onBack };
}

/** The online daemons of the mock's snapshot. */
async function onlineDaemons(mock: ReturnType<typeof createMockApi>) {
  return (await mock.api.orchestrator.getSnapshot()).daemons.filter((d) => d.status === "online");
}

const HIDDEN = { includeHiddenElements: true };
const pick = async (id: SettingsSectionId) => {
  await act(async () => fireEvent.press(screen.getByTestId(`settings-section-${id}`)));
  await act(async () => {});
};
const selected = () => screen.queryAllByRole("tab", { selected: true }).map((t) => t.props.accessibilityLabel as string);
/** The sections whose panels are there, those hidden included, and the ones on the page. */
const built = () => screen.getAllByTestId(/^settings-panel-/, HIDDEN).map((p) => (p.props.testID as string).replace("settings-panel-", ""));
const onPage = () => screen.getAllByTestId(/^settings-panel-/).map((p) => (p.props.testID as string).replace("settings-panel-", ""));

/** One section's card. */
const body = (id: SettingsSectionId) => within(screen.getByTestId(`settings-body-${id}`));

describe("Settings page", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    preferences.getState().setTheme("system");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
  });

  it("reads the section from the address, Account when there is none or it is unknown", () => {
    expect(sectionOf(undefined)).toBe("account");
    expect(sectionOf("tokens")).toBe("tokens");
    expect(sectionOf("nope")).toBe("account");
    // The address of the section that is gone (#3074 FR-003).
    expect(sectionOf("daemons")).toBe("account");
  });

  it("has a tab per section in order (Users for an owner), and shows the address's alone as a titled card", async () => {
    await open("appearance");
    expect(screen.getByTestId("settings-page")).toBeOnTheScreen();
    expect(SETTINGS_SECTIONS).toEqual(["account", "appearance", "projects", "coordinators", "integrations", "tokens", "users"]);
    const names = SETTINGS_SECTIONS.map((id) => screen.getByTestId(`settings-section-${id}`).props.accessibilityLabel);
    expect(names).toEqual(["Account", "Appearance", "Projects", "All coordinators", "Integrations", "Tokens", "Users"]);
    expect(selected()).toEqual(["Appearance"]);
    for (const [i, id] of SETTINGS_SECTIONS.entries()) {
      await pick(id);
      expect(selected()).toEqual([names[i]]);
      expect(onPage()).toEqual([id]);
      expect(body(id).getByRole("header", { name: names[i] })).toBeOnTheScreen();
    }
  });

  it("opens Account when the address names no section, and builds no other", async () => {
    await open(undefined);
    expect(selected()).toEqual(["Account"]);
    expect(built()).toEqual(["account"]);
  });

  it("builds a section when its tab is first opened and keeps it, hidden, after", async () => {
    await open("appearance");
    await pick("tokens");
    expect(built()).toEqual(["appearance", "tokens"]);
    expect(onPage()).toEqual(["tokens"]);
    await pick("appearance");
    expect(built()).toEqual(["appearance", "tokens"]);
    expect(onPage()).toEqual(["appearance"]);
  });

  it("selects what the address names and nothing else: a pick the address does not follow changes nothing", async () => {
    const onSection = jest.fn();
    await renderWithApi(
      <SnapshotProvider>
        <SettingsPage section="account" onSection={onSection} onBack={jest.fn()} />
      </SnapshotProvider>,
      createMockApi(),
    ).view;
    await pick("tokens");
    expect(onSection.mock.calls).toEqual([["tokens"]]);
    expect(selected()).toEqual(["Account"]);
    expect(built()).toEqual(["account"]);
  });

  it("keeps text typed and not saved in two tabs", async () => {
    await open("projects");
    const url = () => screen.getByLabelText("Repository URL of app");
    const name = () => within(screen.getByTestId("settings-orchestrator-tokens")).getByLabelText("Token name");
    await act(async () => fireEvent.changeText(url(), "https://example.com/unsaved.git"));
    await pick("tokens");
    await act(async () => fireEvent.changeText(name(), "unsaved"));
    await pick("projects");
    expect(url().props.value).toBe("https://example.com/unsaved.git");
    await pick("tokens");
    expect(name().props.value).toBe("unsaved");
  });

  it("shows on return the result of a save that finished while its tab was hidden", async () => {
    const mock = createMockApi();
    let refuse!: (e: Error) => void;
    jest.spyOn(mock.api.orchestrator, "updateProject").mockReturnValue(new Promise<never>((_, reject) => (refuse = reject)));
    await open("projects", mock);
    await act(async () => fireEvent.changeText(screen.getByLabelText("Default branch of app"), "develop"));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Save repository of app" })));
    await pick("account");
    await act(async () => refuse(new ApiError("refused")));
    await pick("projects");
    expect(screen.getByTestId("project-group-repository-failure-remote:github.com/acme-org/app")).toBeOnTheScreen();
    expect(screen.getByLabelText("Default branch of app").props.value).toBe("develop");
  });

  it("asks for the tab picked in the address", async () => {
    const { onSection } = await open("account");
    await act(async () => fireEvent.press(screen.getByTestId("settings-section-tokens")));
    expect(onSection).toHaveBeenCalledWith("tokens");
    expect(selected()).toEqual(["Tokens"]);
  });

  it("goes back with its back control", async () => {
    const { onBack } = await open(undefined);
    await act(async () => fireEvent.press(screen.getByTestId("settings-back")));
    expect(onBack).toHaveBeenCalledTimes(1);
  });

  it("gives every daemon switch one home and reads each daemon's settings once", async () => {
    const mock = createMockApi();
    const read = jest.spyOn(mock.api.orchestrator, "getSettings");
    await open("integrations", mock);
    const online = await onlineDaemons(mock);
    const seen: Record<string, string[]> = {};
    for (const section of SETTINGS_SECTIONS) {
      await pick(section);
      // Only the daemon switches (SWITCHES): a section's own fields may hold other switches.
      const all: string[] = [...SWITCH_NAMES.integrations];
      seen[section] = body(section)
        .queryAllByRole("switch")
        // A switch with a caption is named "label. caption".
        .map((s) => (s.props.accessibilityLabel as string).split(". ")[0]!)
        .filter((name) => all.includes(name));
    }
    for (const [section, names] of Object.entries(SWITCH_NAMES)) {
      expect([...seen[section]!].sort()).toEqual(online.flatMap(() => names).sort());
    }
    expect(seen.account).toEqual([]);
    expect(seen.appearance).toEqual([]);
    expect(seen.tokens).toEqual([]);
    expect(seen.projects).toEqual([]);
    expect(read.mock.calls.map(([id]) => id).sort()).toEqual(online.map((d) => d.id).sort());
  });

  // #3109 (FR-006, FR-007, SC-002). The whole list of a tab, so a read that moves above the panels fails here.
  const READS: Record<SettingsSectionId, string[]> = {
    account: [],
    appearance: [],
    projects: ["getProjectFlow", "implementationRules", "listGithubTokens", "listProjectRegistry", "listProjectWarnings", "listUpstreamCredentials", "workerSettings"],
    coordinators: [],
    integrations: ["getLabelMapping", "getSettings"],
    tokens: ["getGithubTokens", "getHeldTokens", "listGithubTokens", "listInterruptedTasks", "listProjectRegistry", "listUpstreamCredentials"],
    users: ["listUsers"],
  };
  it.each(SETTINGS_SECTIONS)("asks for the data of %s when its tab is opened, not before", async (id) => {
    const { mock } = await open("account");
    const sent = () => [...new Set(mock.control.requestLog())];
    expect(sent().filter((name) => name !== "getSnapshot")).toEqual([]);
    await pick(id);
    const first = sent();
    expect(first.sort()).toEqual(READS[id]);
    // Opened again: nothing but the project list, which is read on every return (FR-009).
    await pick("account");
    await pick(id);
    expect(sent()).toEqual(id === "projects" ? ["listProjectRegistry"] : []);
  });

  // #3109 (FR-008).
  it("shows an indicator while the role is not known, none once the app has stopped trying, then the address's tab", async () => {
    const mock = createMockApi();
    mock.control.setRole("unknown");
    await open("tokens", mock);
    expect(screen.getByRole("progressbar", { name: "Loading Settings…" })).toBeOnTheScreen();
    expect(screen.queryByTestId("settings-index")).toBeNull();
    expect(screen.queryAllByTestId(/^settings-panel-/, HIDDEN)).toEqual([]);
    await act(async () => mock.control.goOffline());
    expect(screen.queryByTestId("settings-loading")).toBeNull();
    await act(async () => mock.control.restoreConnection());
    expect(screen.getByTestId("settings-loading")).toBeOnTheScreen();
    await act(async () => mock.control.setRole("owner"));
    expect(screen.queryByTestId("settings-loading")).toBeNull();
    expect(selected()).toEqual(["Tokens"]);
  });

  it("asks nothing for Account and Appearance with no daemon online either", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    jest.spyOn(mock.api.orchestrator, "getSnapshot").mockResolvedValue({ ...snap, daemons: [], projects: [], locations: [], sessions: [] });
    mock.control.requestLog();
    await open("account", mock);
    await pick("appearance");
    expect(mock.control.requestLog()).toEqual([]);
    await pick("integrations");
    expect(mock.control.requestLog()).toEqual(["listProvisioners"]);
  });

  // #3074 FR-001, FR-002, FR-026: daemons are the orchestrator's to look after.
  it.each(["owner", "operator", "viewer"] as const)("has no Daemons section and none of its controls, for an %s", async (role) => {
    const mock = createMockApi();
    mock.control.setRole(role);
    mock.control.pushChange({ kind: "upsert", entity: { type: "provisioned", value: { id: "prov-a", name: "daemon-a", kind: "kubernetes", desired: "stopped", state: "stopped" } } });
    mock.control.setEnvNotice(daemonId("d1"), ["EDITOR"]);
    await open(undefined, mock);
    expect(screen.getByTestId("settings-page")).toBeOnTheScreen();
    expect(screen.queryByTestId("settings-section-daemons")).toBeNull();
    expect(screen.queryByTestId("settings-body-daemons")).toBeNull();
    expect(screen.queryByRole("header", { name: "Daemons" })).toBeNull();
    for (const name of [/^(Add|Edit|Start|Stop|Replace|Remove) (provisioned )?daemon/i, /daemon-a|workstation|build-box/, /^Reconnect$/, /^Forget$/, /^Revoke/, /^Create token$/, /Claude Code/, /^Dismiss the notice/]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
    for (const name of ["Worktree guard", "Save terminal history"]) expect(screen.queryByRole("switch", { name })).toBeNull();
    for (const text of [/unless you choose another/, "Environment include", "Start script", /^Certificate/, /^Claude Code: /, /no longer inherit/, "Variables for every project of this daemon"]) expect(screen.queryByText(text)).toBeNull();
  });

  it("puts the label mapping, the Jira tokens and the PR-off hint under Integrations", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateSettings(daemonId("d1"), { jira: true, pullRequests: false });
    await open("integrations", mock);
    const d1 = within(screen.getByTestId("settings-integrations-d1"));
    expect(d1.getByText("Branch type from issue label")).toBeOnTheScreen();
    expect(d1.getByText("Jira tokens")).toBeOnTheScreen();
    expect(d1.getByTestId("settings-pr-off")).toBeOnTheScreen();
  });

  it("puts the orchestrator's and each daemon's GitHub tokens under Tokens", async () => {
    const mock = createMockApi();
    await open("tokens", mock);
    expect(body("tokens").getByTestId("settings-orchestrator-tokens")).toBeOnTheScreen();
    for (const d of await onlineDaemons(mock)) expect(within(body("tokens").getByTestId(`settings-tokens-${d.id}`)).getAllByText("GitHub token").length).toBeGreaterThan(0);
  });

  it("holds the language and the theme under Appearance", async () => {
    await open("appearance");
    expect(body("appearance").getByRole("radiogroup", { name: "Language" })).toBeOnTheScreen();
    const theme = body("appearance").getByTestId("theme-choice");
    for (const name of ["System", "Light", "Dark"]) expect(within(theme).getByRole("radio", { name })).toBeOnTheScreen();
    expect(within(theme).getByRole("radio", { name: "System" })).toBeChecked();
    await act(async () => fireEvent.press(within(theme).getByRole("radio", { name: "Dark" })));
    expect(preferences.getState().theme).toBe("dark");
    expect(within(theme).getByRole("radio", { name: "Dark" })).toBeChecked();
  });

  it("shows the signed-in identity and signs out under Account", async () => {
    const mock = createMockApi();
    await mock.api.auth.signIn("github");
    const signOut = jest.spyOn(mock.api.auth, "signOut");
    await open("account", mock);
    expect(body("account").getByTestId("settings-identity")).toHaveTextContent(`Signed in as ${mock.api.auth.currentSession()!.identity.name}`);
    await act(async () => fireEvent.press(body("account").getByRole("button", { name: "Sign out" })));
    expect(signOut).toHaveBeenCalledTimes(1);
    expect(routerCalls.replace).toHaveBeenCalledWith("/sign-in");
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open("appearance");
    expect(screen.getByTestId("settings-section-appearance").props.accessibilityLabel).toBe("Wygląd");
    expect(within(body("appearance").getByTestId("theme-choice")).getByRole("radio", { name: "Ciemny" })).toBeOnTheScreen();
  });
});
