// The Settings page (2174 FR-013-FR-016, research R6; #2277 M2 FR-008-FR-011, research R8; #2381 M5.6):
// a full window of its own, a top bar with a way back, the section index as tabs under it and one
// scrolling grid of section cards (Account, Appearance, Projects, Coordinators, Daemons, Integrations,
// Tokens) that fills the width: two short sections share a row, any other has its own, and one below
// 600 px stands under the other. The bar and the tabs stay while the cards scroll. `?section=` scrolls
// to its card; the index marks the card in view. Each online daemon's settings are read once for the
// page, whichever sections show them.
import { userProjects } from "@micold/protocol";
import React, { useCallback, useEffect, useRef, useState } from "react";
import { ScrollView, View, type NativeScrollEvent, type NativeSyntheticEvent } from "react-native";
import { Divider, useTheme } from "react-native-paper";
import { AppButton, AppText } from "../../../ui";
import { useApi } from "../../../platform/api/ApiProvider";
import { useCallerRole, useMayChange } from "../../../platform/api/useMayChange";
import { useSession } from "../../access/SessionProvider";
import { ChoiceGroup } from "../../../ui/ChoiceGroup";
import { BACK_ICON, IconAction } from "../../../ui/IconAction";
import { LocalePicker } from "./LocalePicker";
import { ReadOnlyNotice } from "../../../ui/ReadOnlyNotice";
import { SectionIndex } from "./SectionIndex";
import { SettingsCard, SettingsColumns } from "../../../ui/SettingsCard";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { useReducedMotion } from "../../../platform/reducedMotion";
import { THEMES, usePreferences } from "../../../platform/preferences";
import { useLayout } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { useSignOut } from "../../access/signOut";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { useNoDaemon } from "../../fleet/noDaemon";
import { NoDaemonNotice } from "../../fleet/NoDaemonNotice";
import { DaemonConnections } from "../../fleet/DaemonConnections";
import { ProvisionedDaemons } from "../../fleet/ProvisionedDaemons";
import { DaemonSettingsProvider, DaemonTokens, DaemonsSettings, IntegrationsSettings } from "../../fleet/DaemonSettingsSection";
import { OrchestratorGithubTokens, OrchestratorProjectsSection, OrchestratorTokensProvider } from "../../trackers/OrchestratorGithubTokens";
import { DefaultModelsSettings } from "../../coordination/DefaultModelsSettings";
import { ViewerProjectRepositories } from "../../workspaces/OrchestratorProjects";
import { OrchestratorUpstreams } from "../../access/OrchestratorUpstreams";
import { Users } from "../../access/Users";
import { useUsers } from "../../access/useUsers";

export const SETTINGS_SECTIONS = ["account", "appearance", "projects", "coordinators", "daemons", "integrations", "tokens", "users"] as const;
export type SettingsSectionId = (typeof SETTINGS_SECTIONS)[number];

const TITLES: Record<SettingsSectionId, MessageId> = {
  account: "shell.account",
  appearance: "settings.section.appearance",
  projects: "settings.orchestratorProjects.title",
  coordinators: "coordinator.section.title",
  daemons: "settings.daemons.title",
  integrations: "settings.section.integrations",
  tokens: "settings.section.tokens",
  users: "settings.section.users",
};

/** The section `?section=` names; Account for none or one that does not exist. */
export function sectionOf(raw: string | undefined): SettingsSectionId {
  return (SETTINGS_SECTIONS as readonly string[]).includes(raw ?? "") ? (raw as SettingsSectionId) : "account";
}

/** The short sections: two of them in a row stand side by side in a wide window. */
const SHORT: readonly SettingsSectionId[] = ["account", "appearance", "coordinators", "integrations"];
/** How far below a card's top the view may be and still count it as the current one, in px. */
const CURRENT_SLACK = 24;
export interface SettingsPageProps {
  /** The section in the address; undefined when it names none. */
  section: SettingsSectionId | undefined;
  /** A section was picked in the index: the address names it. */
  onSection(section: SettingsSectionId): void;
  /** The way back to the page Settings was opened from. */
  onBack(): void;
}

/** The rows `sections` stand in, in their order: two short neighbours share one when `wide`. */
export function rowsOf(sections: readonly SettingsSectionId[], wide: boolean): SettingsSectionId[][] {
  const rows: SettingsSectionId[][] = [];
  for (const id of sections) {
    const last = rows[rows.length - 1];
    if (wide && last?.length === 1 && SHORT.includes(last[0]!) && SHORT.includes(id)) last.push(id);
    else rows.push([id]);
  }
  return rows;
}

/**
 * The section whose card holds the line `y` px below the top of the page; the last row's when the page
 * is scrolled to its end. Cards of one row hold the same line: the one already `marked` stays marked,
 * the row's first otherwise.
 */
export function currentSection(tops: Partial<Record<SettingsSectionId, number>>, y: number, atEnd = false, marked?: SettingsSectionId): SettingsSectionId {
  let current: SettingsSectionId = SETTINGS_SECTIONS[0];
  for (const id of SETTINGS_SECTIONS) {
    const top = tops[id];
    if (top !== undefined && top !== tops[current] && (atEnd || top <= y + CURRENT_SLACK)) current = id;
  }
  return marked && tops[marked] !== undefined && tops[marked] === tops[current] ? marked : current;
}

/**
 * Each section card's top from the heights of the rows before its own: the rows stand one under the
 * other, `gap` apart below `padding`, each as tall as its tallest card. A card that moves without
 * changing size reports no layout (react-native-web watches sizes), so its top is never read from its
 * own layout.
 */
export function topsOf(heights: Partial<Record<SettingsSectionId, number>>, rows: readonly (readonly SettingsSectionId[])[], padding: number, gap: number): Partial<Record<SettingsSectionId, number>> {
  const tops: Partial<Record<SettingsSectionId, number>> = {};
  let y = padding;
  for (const row of rows) {
    const known = row.map((id) => heights[id]);
    if (known.some((h) => h === undefined)) break;
    for (const id of row) tops[id] = y;
    y += Math.max(...(known as number[])) + gap;
  }
  return tops;
}

/** How long after a pick the page keeps its card in view while the sections above it load and grow, in ms. */
const FOLLOW_MS = 3_000;

export function SettingsPage({ section, onSection, onBack }: SettingsPageProps) {
  const t = useT();
  const theme = useTheme();
  const { wide } = useLayout();
  const reducedNow = useReducedMotion();
  // Read when scrolling, so a change of the setting does not scroll again by itself.
  const reduced = useRef(reducedNow);
  reduced.current = reducedNow;
  const scroll = useRef<React.ComponentRef<typeof ScrollView>>(null);
  const padding = wide ? spacing.lg : spacing.sm;
  // Users is for owners (#1953 FR-011): its entry shows once the orchestrator has let the read through,
  // and its card also for an address that names it, so a non-owner sees the not-allowed state there.
  const owner = useUsers().status === "ready";
  const shown = SETTINGS_SECTIONS.filter((id) => id !== "users" || owner || section === "users");
  const heights = useRef<Partial<Record<SettingsSectionId, number>>>({});
  const tops = () => topsOf(heights.current, rowsOf(shown, wide), padding, spacing.lg);
  const [current, setCurrent] = useState<SettingsSectionId>(section ?? "account");
  // The section last asked for (the address's, then each pick) and when: while the sections above it
  // load, its card moves down, and the page follows it for FOLLOW_MS.
  const target = useRef<{ id: SettingsSectionId; at: number } | undefined>(undefined);
  // While the page scrolls to a pick, the index keeps the pick marked.
  const picking = useRef(0);
  const bringIntoView = (animated: boolean) => {
    const goal = target.current;
    if (!goal || Date.now() - goal.at > FOLLOW_MS) return;
    const y = tops()[goal.id];
    if (y === undefined) return;
    scroll.current?.scrollTo({ y, animated: animated && !reduced.current });
  };
  const scrollTo = (id: SettingsSectionId) => {
    setCurrent(id);
    target.current = { id, at: Date.now() };
    picking.current = Date.now();
    bringIntoView(true);
  };
  const scrollToRef = useRef(scrollTo);
  scrollToRef.current = scrollTo;
  useEffect(() => {
    if (section) scrollToRef.current(section);
  }, [section]);
  const onLayout = useCallback((id: SettingsSectionId, height: number) => {
    heights.current[id] = height;
  }, []);
  const onScroll = (e: NativeSyntheticEvent<NativeScrollEvent>) => {
    if (Date.now() - picking.current < 1_000) return;
    const { contentOffset, layoutMeasurement, contentSize } = e.nativeEvent;
    const atEnd = contentOffset.y + layoutMeasurement.height >= contentSize.height - 1;
    setCurrent((marked) => currentSection(tops(), contentOffset.y, atEnd, marked));
  };
  const pick = (id: SettingsSectionId) => {
    scrollTo(id);
    onSection(id);
  };
  // A viewer gets the notice in place of every section, nearly each one writes (#1736 D3), and Projects read only, its repositories and worker settings alone (#2778 D20, #2996 FR-031). A caller whose role is not known yet gets neither until it is (FR-002).
  const mayChange = useMayChange();
  const viewer = useCallerRole() === "viewer";
  const entries = SETTINGS_SECTIONS.filter((id) => id !== "users" || owner).map((id) => ({ id, label: t(TITLES[id]) }));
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
      {mayChange ? <SectionIndex entries={entries} current={current} onSelect={pick} label={t("settings.sections")} testIDPrefix="settings-section-" testID="settings-index" /> : null}
      <Divider />
      <ScrollView
        ref={scroll}
        testID="settings-content"
        style={{ flex: 1 }}
        onScroll={onScroll}
        onContentSizeChange={() => bringIntoView(false)}
        onScrollBeginDrag={() => {
          target.current = undefined;
          picking.current = 0;
        }}
        scrollEventThrottle={64}
        contentContainerStyle={{ flexDirection: "row", flexWrap: "wrap", padding, gap: spacing.lg }}
      >
        {mayChange ? <SettingsSections sections={shown} onLayout={onLayout} /> : viewer ? <ViewerSettings /> : null}
      </ScrollView>
    </View>
  );
}

/** A viewer's page: the read-only notice, then Projects read only, its repositories and worker settings alone (#2778 US12 s6, D20; #2996 FR-031). */
function ViewerSettings() {
  const t = useT();
  return (
    <>
      <View style={{ width: "100%" }}>
        <ReadOnlyNotice reason="settings" />
      </View>
      <SettingsCard level="section" testID="settings-viewer-body-projects" title={t(TITLES.projects)}>
        <ViewerProjectRepositories />
      </SettingsCard>
    </>
  );
}

/** The content of `sections`, in their order, over one read of each online daemon's settings. */
export function SettingsSections({ sections, onLayout }: { sections: readonly SettingsSectionId[]; onLayout?(id: SettingsSectionId, height: number): void }) {
  const t = useT();
  const { wide } = useLayout();
  const snapshot = useSnapshot((s) => s.snapshot);
  const known = snapshot?.daemons ?? [];
  const online = known.filter((d) => d.status === "online");
  return (
    <DaemonSettingsProvider daemons={online.map((d) => d.id)}>
      <OrchestratorTokensProvider>
        {sections.map((id) => (
          <SettingsCard key={id} level="section" half={wide && SHORT.includes(id)} testID={`settings-body-${id}`} title={t(TITLES[id])} onLayout={(e) => onLayout?.(id, e.nativeEvent.layout.height)}>
            <SectionBody id={id} />
          </SettingsCard>
        ))}
      </OrchestratorTokensProvider>
    </DaemonSettingsProvider>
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
    case "daemons":
      return (
        <>
          <SettingsColumns>
            <DaemonConnections daemons={known} />
            <ProvisionedDaemons />
          </SettingsColumns>
          {noDaemon}
          {online.map((d) => (
            <DaemonsSettings key={d.id} daemon={d} />
          ))}
        </>
      );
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
