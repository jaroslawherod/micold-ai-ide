// 2174 T064 (US4 scenario 1, FR-013, research R6): the Settings page lists the sections Account,
// Appearance, Integrations and Tokens; each daemon's settings read once; Appearance holds the language and the theme; Account the
// identity and Sign out. #2277 M2 (FR-008-FR-010, research R8): one page of section cards, Projects
// among them, an index marking the current one, and a back control.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { SETTINGS_SECTIONS, SettingsPage, currentSection, rowsOf, sectionOf, topsOf, type SettingsSectionId } from "../../../../src/features/platform/settings/SettingsPage";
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

async function open(section: SettingsSectionId | undefined, mock = createMockApi(), onSection = jest.fn(), onBack = jest.fn()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsPage section={section} onSection={onSection} onBack={onBack} />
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

  it("indexes the sections in order (Users for an owner), shows each as a titled card and marks the address's", async () => {
    await open("appearance");
    expect(screen.getByTestId("settings-page")).toBeOnTheScreen();
    expect(SETTINGS_SECTIONS).toEqual(["account", "appearance", "projects", "coordinators", "integrations", "tokens", "users"]);
    const names = SETTINGS_SECTIONS.map((id) => screen.getByTestId(`settings-section-${id}`).props.accessibilityLabel);
    expect(names).toEqual(["Account", "Appearance", "Projects", "Coordinators", "Integrations", "Tokens", "Users"]);
    for (const [i, id] of SETTINGS_SECTIONS.entries()) expect(body(id).getByRole("header", { name: names[i] })).toBeOnTheScreen();
    expect(screen.getByTestId("settings-section-appearance").props["aria-current"]).toBe("location");
    expect(screen.getByTestId("settings-section-account").props["aria-current"]).toBeUndefined();
  });

  it("marks the section picked in the index and asks for it in the address", async () => {
    const { onSection } = await open("account");
    await act(async () => fireEvent.press(screen.getByTestId("settings-section-tokens")));
    expect(onSection).toHaveBeenCalledWith("tokens");
    expect(screen.getByTestId("settings-section-tokens").props["aria-current"]).toBe("location");
  });

  it("marks the section whose card is at the top of the view", () => {
    const tops = { account: 0, appearance: 300, projects: 700, tokens: 1500 };
    expect(currentSection(tops, 0)).toBe("account");
    expect(currentSection(tops, 290)).toBe("appearance");
    expect(currentSection(tops, 1000)).toBe("projects");
    expect(currentSection(tops, 9999)).toBe("tokens");
  });

  it("keeps the marked one of two cards that share a row, and marks the row's first otherwise", () => {
    const tops = { account: 20, appearance: 20, projects: 300 };
    expect(currentSection(tops, 0)).toBe("account");
    expect(currentSection(tops, 0, false, "appearance")).toBe("appearance");
    expect(currentSection(tops, 290, false, "appearance")).toBe("projects");
    expect(currentSection(tops, 0, false, "projects")).toBe("account");
  });

  it("puts two short neighbours in one row of a wide window, and any other section in its own", () => {
    expect(rowsOf(SETTINGS_SECTIONS, true)).toEqual([["account", "appearance"], ["projects"], ["coordinators"], ["integrations"], ["tokens"], ["users"]]);
    expect(rowsOf(SETTINGS_SECTIONS, false)).toEqual(SETTINGS_SECTIONS.map((id) => [id]));
  });

  it("marks the last section when the column is scrolled to its end", () => {
    expect(currentSection({ account: 0, appearance: 300, tokens: 3300 }, 3000, true)).toBe("tokens");
  });

  it("works out each card's top from the heights of the cards above it", () => {
    const stacked = [["account"], ["appearance"], ["projects"]] as const;
    expect(topsOf({ account: 100, appearance: 200, projects: 50 }, stacked, 16, 24)).toEqual({ account: 16, appearance: 140, projects: 364 });
    // A card not laid out yet leaves the ones after it unknown.
    expect(topsOf({ account: 100, projects: 50 }, stacked, 16, 24)).toEqual({ account: 16 });
  });

  it("gives the cards of one row the same top, and the next row the tallest one's end", () => {
    const rows = [["account", "appearance"], ["projects"], ["tokens"]] as const;
    expect(topsOf({ account: 100, appearance: 200, projects: 50, tokens: 10 }, rows, 16, 24)).toEqual({ account: 16, appearance: 16, projects: 240, tokens: 314 });
    // A row with a card not laid out yet has no top, and neither have the rows after it.
    expect(topsOf({ account: 100, projects: 50 }, rows, 16, 24)).toEqual({});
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
      // Only the daemon switches (SWITCHES): a section's own fields may hold other switches.
      const all: string[] = [...SWITCH_NAMES.integrations];
      seen[section] = body(section)
        .queryAllByRole("switch")
        .map((s) => s.props.accessibilityLabel as string)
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
