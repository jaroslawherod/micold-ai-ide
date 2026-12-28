// The Settings page (2174 FR-013-FR-016, research R6; #2277 M2 FR-008-FR-011, research R8; #3109): a full
// window of its own, a top bar with a way back, and a tab per section (Account, Appearance, Projects,
// Coordinators, Integrations, Tokens, and Users for an owner) over the panel of the selected one. The bar and
// the tabs stay while a panel scrolls. `?section=` is the selection: a pick changes the address, never a copy
// of it here. A section is built when its tab is first opened. Each online daemon's settings are read once
// for the page, whichever sections show them.
import { userProjects } from "@micold/protocol";
import React, { useState, type ReactNode } from "react";
import { ScrollView, View } from "react-native";
import { Divider, useTheme } from "react-native-paper";
import { AppButton, AppTabPanel, AppTabs, AppText } from "../../../ui";
import { useApi } from "../../../platform/api/ApiProvider";
import { useCallerRole, useMayChange } from "../../../platform/api/useMayChange";
import { useSession } from "../../access/SessionProvider";
import { ChoiceGroup } from "../../../ui/ChoiceGroup";
import { BACK_ICON, IconAction } from "../../../ui/IconAction";
import { LocalePicker } from "./LocalePicker";
import { ReadOnlyNotice } from "../../../ui/ReadOnlyNotice";
import { SettingsCard, SettingsColumns } from "../../../ui/SettingsCard";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { THEMES, usePreferences } from "../../../platform/preferences";
import { useLayout } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { useSignOut } from "../../access/signOut";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { useNoDaemon } from "../../fleet/noDaemon";
import { NoDaemonNotice } from "../../fleet/NoDaemonNotice";
import { DaemonSettingsProvider, DaemonTokens, IntegrationsSettings } from "../../fleet/DaemonSettingsSection";
import { OrchestratorGithubTokens, OrchestratorProjectsSection, OrchestratorTokensProvider } from "../../trackers/OrchestratorGithubTokens";
import { DefaultModelsSettings } from "../../coordination/DefaultModelsSettings";
import { ViewerProjectRepositories } from "../../workspaces/OrchestratorProjects";
import { OrchestratorUpstreams } from "../../access/OrchestratorUpstreams";
import { Users } from "../../access/Users";

export const SETTINGS_SECTIONS = ["account", "appearance", "projects", "coordinators", "integrations", "tokens", "users"] as const;
export type SettingsSectionId = (typeof SETTINGS_SECTIONS)[number];

const TITLES: Record<SettingsSectionId, MessageId> = {
  account: "shell.account",
  appearance: "settings.section.appearance",
  projects: "settings.orchestratorProjects.title",
  coordinators: "coordinator.section.title",
  integrations: "settings.section.integrations",
  tokens: "settings.section.tokens",
  users: "settings.section.users",
};

/** The section `?section=` names; Account for none or one that does not exist. */
export function sectionOf(raw: string | undefined): SettingsSectionId {
  return (SETTINGS_SECTIONS as readonly string[]).includes(raw ?? "") ? (raw as SettingsSectionId) : "account";
}

export interface SettingsPageProps {
  /** The section in the address, which is the selected one; undefined, for Account, when it names none. */
  section: SettingsSectionId | undefined;
  /** A tab was picked: the address names its section. */
  onSection(section: SettingsSectionId): void;
  /** The way back to the page Settings was opened from. */
  onBack(): void;
}

export function SettingsPage({ section = "account", onSection, onBack }: SettingsPageProps) {
  const t = useT();
  const theme = useTheme();
  // A viewer gets the notice in place of every section, nearly each one writes (#1736 D3), and Projects read only, its repositories and worker settings alone (#2778 D20, #2996 FR-031). A caller whose role is not known yet gets neither until it is (FR-002).
  const mayChange = useMayChange();
  const viewer = useCallerRole() === "viewer";
  return (
    <View testID="settings-page" style={{ flex: 1, backgroundColor: theme.colors.background }}>
      <View role="banner" style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, paddingHorizontal: spacing.xs, minHeight: 64 }}>
        <IconAction icon={BACK_ICON} mirrored label={t("settings.close")} onPress={onBack} testID="settings-back" />
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="title" level={1} numberOfLines={1}>
            {t("settings.title")}
          </AppText>
        </View>
      </View>
      {mayChange ? <SettingsTabs section={section} onSection={onSection} /> : <Divider />}
      {viewer ? <ViewerSettings /> : null}
    </View>
  );
}

/**
 * The tabs and the panels opened so far (#3109). A section is built when its tab is first opened and then
 * stays, hidden, so what was typed in it and a save under way stay too.
 */
function SettingsTabs({ section, onSection }: { section: SettingsSectionId; onSection(section: SettingsSectionId): void }) {
  const t = useT();
  // Users is for owners (#1953 FR-011), by the role the app knows already (#3109 FR-002). Its address still
  // opens its panel for an operator, which says that they are not allowed.
  const owner = useCallerRole() === "owner";
  const listed = SETTINGS_SECTIONS.filter((id) => id !== "users" || owner);
  const [opened, setOpened] = useState<ReadonlySet<SettingsSectionId>>(() => new Set([section]));
  if (!opened.has(section)) setOpened(new Set([...opened, section]));
  return (
    <>
      <AppTabs
        tabs={listed.map((id) => ({ id, label: t(TITLES[id]) }))}
        selected={listed.includes(section) ? section : undefined}
        onSelect={onSection}
        label={t("settings.sections")}
        idPrefix="settings"
        testIDPrefix="settings-section-"
        testID="settings-index"
      />
      <Divider />
      <SettingsData>
        {SETTINGS_SECTIONS.filter((id) => id === section || (opened.has(id) && listed.includes(id))).map((id) => (
          <AppTabPanel key={id} id={id} idPrefix="settings" shown={id === section} label={listed.includes(id) ? undefined : t(TITLES[id])} testID={`settings-panel-${id}`}>
            <SettingsSection id={id} />
          </AppTabPanel>
        ))}
      </SettingsData>
    </>
  );
}

/** A viewer's page: the read-only notice, then Projects read only, its repositories and worker settings alone (#2778 US12 s6, D20; #2996 FR-031). */
function ViewerSettings() {
  const t = useT();
  const { wide } = useLayout();
  return (
    <ScrollView style={{ flex: 1 }} contentContainerStyle={{ padding: wide ? spacing.lg : spacing.sm, gap: spacing.lg }}>
      <ReadOnlyNotice reason="settings" />
      <SettingsCard level="section" testID="settings-viewer-body-projects" title={t(TITLES.projects)}>
        <ViewerProjectRepositories />
      </SettingsCard>
    </ScrollView>
  );
}

/** What more than one section reads, once for the page: each online daemon's settings and the orchestrator's tokens. */
export function SettingsData({ children }: { children: ReactNode }) {
  const snapshot = useSnapshot((s) => s.snapshot);
  const online = (snapshot?.daemons ?? []).filter((d) => d.status === "online");
  return (
    <DaemonSettingsProvider daemons={online.map((d) => d.id)}>
      <OrchestratorTokensProvider>{children}</OrchestratorTokensProvider>
    </DaemonSettingsProvider>
  );
}

/** One section: its card and what is in it. */
export function SettingsSection({ id }: { id: SettingsSectionId }) {
  const t = useT();
  return (
    <SettingsCard level="section" testID={`settings-body-${id}`} title={t(TITLES[id])}>
      <SectionBody id={id} />
    </SettingsCard>
  );
}

function SectionBody({ id }: { id: SettingsSectionId }) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const known = snapshot?.daemons ?? [];
  const online = known.filter((d) => d.status === "online");
  const state = useNoDaemon();
  const noDaemon = state ? <NoDaemonNotice t={t} state={state} /> : null;
  switch (id) {
    case "account":
      return <AccountSection />;
    case "appearance":
      return <AppearanceSection />;
    case "projects":
      return <OrchestratorProjectsSection />;
    case "coordinators":
      return <DefaultModelsSettings />;
    case "integrations":
      return (
        <>
          {noDaemon}
          {online.map((d) => (
            <IntegrationsSettings key={d.id} daemon={d} projects={userProjects(snapshot?.projects ?? []).filter((p) => p.daemonId === d.id && !p.clone)} />
          ))}
        </>
      );
    case "users":
      return <Users />;
    case "tokens":
      return (
        <SettingsColumns>
          <OrchestratorGithubTokens weight={2} />
          <OrchestratorUpstreams weight={3} />
          {online.map((d) => (
            <DaemonTokens key={d.id} daemon={d} />
          ))}
        </SettingsColumns>
      );
  }
}

function AccountSection() {
  const t = useT();
  const { auth } = useApi();
  const signOut = useSignOut();
  const name = useSession((s) => s.session?.identity.name) ?? auth.currentSession()?.identity.name;
  return (
    <View style={{ gap: spacing.md, alignItems: "flex-start" }}>
      <AppText testID="settings-identity">
        {name ? t("settings.account.signedInAs", { name }) : t("settings.account.unknown")}
      </AppText>
      <AppButton label={t("shell.signOut")} emphasis="tonal" icon="logout" onPress={() => void signOut()} />
    </View>
  );
}

function AppearanceSection() {
  const t = useT();
  const theme = usePreferences((s) => s.theme);
  const setTheme = usePreferences((s) => s.setTheme);
  return (
    <>
      <SettingsCard testID="settings-language" title={t("locale.picker.label")}>
        <LocalePicker />
      </SettingsCard>
      <SettingsCard testID="settings-theme" title={t("settings.theme.label")}>
        <ChoiceGroup
          testID="theme-choice"
          label={t("settings.theme.label")}
          value={theme}
          options={THEMES.map((value) => ({ value, label: t(`settings.theme.${value}` as MessageId) }))}
          onChange={setTheme}
          optionTestIDPrefix="theme-"
        />
      </SettingsCard>
    </>
  );
}
