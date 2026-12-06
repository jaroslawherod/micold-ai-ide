// The Settings page (2174 FR-013-FR-016, research R6): the sections Account, Appearance, Daemons,
// Integrations and Tokens, the shown one named by `?section=`. Wide, the list of sections sits beside
// the content; below 600 px the list is a level of its own and a section opens over it, with a way
// back. Each online daemon's settings are read once for the page, whichever sections show them.
import React, { useEffect, useRef, useState } from "react";
import { Pressable, ScrollView, View } from "react-native";
import { Button, Divider, Text, useTheme } from "react-native-paper";
import { useApi } from "../../api/ApiProvider";
import { useSession } from "../../auth/SessionProvider";
import { ChoiceGroup } from "../../components/ChoiceGroup";
import { BACK_ICON, IconAction } from "../../components/IconAction";
import { ModalDrawer } from "../../components/ModalDrawer";
import { LocalePicker } from "../../components/LocalePicker";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { useFocusRing } from "../../platform/focusRing";
import { THEMES, usePreferences } from "../../platform/preferences";
import { useLayout } from "../../theme/layout";
import { shape, spacing } from "../../theme/tokens.generated";
import { useSignOut } from "../shell/signOut";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { DaemonConnections } from "./DaemonConnections";
import { DaemonSettingsProvider, DaemonTokens, DaemonsSettings, IntegrationsSettings } from "./DaemonSettingsSection";
import { OrchestratorGithubTokens } from "./OrchestratorGithubTokens";
import { OrchestratorUpstreams } from "./OrchestratorUpstreams";

export const SETTINGS_SECTIONS = ["account", "appearance", "daemons", "integrations", "tokens"] as const;
export type SettingsSectionId = (typeof SETTINGS_SECTIONS)[number];

const TITLES: Record<SettingsSectionId, MessageId> = {
  account: "shell.account",
  appearance: "settings.section.appearance",
  daemons: "settings.daemons.title",
  integrations: "settings.section.integrations",
  tokens: "settings.section.tokens",
};

/** The section `?section=` names; Account for none or one that does not exist. */
export function sectionOf(raw: string | undefined): SettingsSectionId {
  return (SETTINGS_SECTIONS as readonly string[]).includes(raw ?? "") ? (raw as SettingsSectionId) : "account";
}

/** The width of the section list beside the content, in px. */
const LIST_WIDTH = 240;

export interface SettingsPageProps {
  /** The section in the address; undefined when it names none. */
  section: SettingsSectionId | undefined;
  /** Show another section; undefined goes back to the list (below 600 px). */
  onSection(section: SettingsSectionId | undefined): void;
}

export function SettingsPage({ section, onSection }: SettingsPageProps) {
  const t = useT();
  const { wide } = useLayout();
  // Wide, a page with no section shows Account; narrow, it shows the list.
  const shown = section ?? (wide ? "account" : undefined);
  const [drawerOpen, setDrawerOpen] = useState(false);
  // The drawer closes with the narrow section view it belongs to (Back, or widening past 600 px).
  useEffect(() => {
    if (!shown || wide) setDrawerOpen(false);
  }, [shown, wide]);
  const menu = useRef<React.ComponentRef<typeof View>>(null);
  const list = <SectionList selected={shown} onSelect={onSection} />;
  const content = shown ? (
    <ScrollView testID="settings-content" style={{ flex: 1 }} contentContainerStyle={{ padding: spacing.lg, gap: spacing.lg }}>
      <Text variant="headlineSmall" accessibilityRole="header">
        {t(TITLES[shown])}
      </Text>
      <SettingsSections sections={[shown]} />
    </ScrollView>
  ) : null;
  if (wide) {
    return (
      <View testID="settings-page" style={{ flex: 1, flexDirection: "row" }}>
        <View style={{ width: LIST_WIDTH, flexShrink: 0, padding: spacing.sm }}>{list}</View>
        <Divider style={{ width: 1, height: "100%" }} />
        {content}
      </View>
    );
  }
  return (
    <View testID="settings-page" style={{ flex: 1 }}>
      {shown ? (
        <>
          <View style={{ flexDirection: "row", alignItems: "center", paddingHorizontal: spacing.xs }}>
            <IconAction icon={BACK_ICON} mirrored label={t("settings.back")} onPress={() => onSection(undefined)} testID="settings-back" />
            <IconAction ref={menu} icon="menu" label={t("settings.sections.open")} onPress={() => setDrawerOpen(true)} testID="settings-drawer-open" />
          </View>
          {content}
          <ModalDrawer open={drawerOpen} onClose={() => setDrawerOpen(false)} returnFocusTo={menu} label={t("settings.sections")}>
            <View style={{ padding: spacing.sm }}>
              <SectionList
                selected={shown}
                onSelect={(id) => {
                  setDrawerOpen(false);
                  onSection(id);
                }}
              />
            </View>
          </ModalDrawer>
        </>
      ) : (
        <ScrollView contentContainerStyle={{ padding: spacing.sm }}>{list}</ScrollView>
      )}
    </View>
  );
}

function SectionList({ selected, onSelect }: { selected: SettingsSectionId | undefined; onSelect(id: SettingsSectionId): void }) {
  const t = useT();
  return (
    <View accessibilityRole="tablist" accessibilityLabel={t("settings.sections")} style={{ gap: spacing.xs }}>
      {SETTINGS_SECTIONS.map((id) => (
        <SectionItem key={id} id={id} label={t(TITLES[id])} selected={id === selected} onPress={() => onSelect(id)} />
      ))}
    </View>
  );
}

function SectionItem({ id, label, selected, onPress }: { id: SettingsSectionId; label: string; selected: boolean; onPress(): void }) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  return (
    <Pressable
      testID={`settings-section-${id}`}
      accessibilityRole="tab"
      accessibilityLabel={label}
      accessibilityState={{ selected }}
      aria-selected={selected}
      onPress={onPress}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[
        {
          minHeight: 48,
          justifyContent: "center",
          paddingHorizontal: spacing.md,
          borderRadius: shape.full,
          backgroundColor: selected ? theme.colors.secondaryContainer : "transparent",
        },
        ring.style,
      ]}
    >
      <Text variant="labelLarge" style={{ color: selected ? theme.colors.onSecondaryContainer : theme.colors.onSurfaceVariant }}>
        {label}
      </Text>
    </Pressable>
  );
}

/** The content of `sections`, one after the other, over one read of each online daemon's settings. */
export function SettingsSections({ sections }: { sections: readonly SettingsSectionId[] }) {
  const snapshot = useSnapshot((s) => s.snapshot);
  const known = snapshot?.daemons ?? [];
  const online = known.filter((d) => d.status === "online");
  return (
    <DaemonSettingsProvider daemons={online.map((d) => d.id)}>
      <View style={{ gap: spacing.lg }}>
        {sections.map((id) => (
          <View key={id} testID={`settings-body-${id}`} style={{ gap: spacing.lg }}>
            <SectionBody id={id} />
          </View>
        ))}
      </View>
    </DaemonSettingsProvider>
  );
}

function SectionBody({ id }: { id: SettingsSectionId }) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const known = snapshot?.daemons ?? [];
  const online = known.filter((d) => d.status === "online");
  const noDaemon = online.length === 0 ? <Text variant="bodyMedium">{t("settings.noDaemon")}</Text> : null;
  switch (id) {
    case "account":
      return <AccountSection />;
    case "appearance":
      return <AppearanceSection />;
    case "daemons":
      return (
        <>
          <DaemonConnections daemons={known} />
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
            <IntegrationsSettings key={d.id} daemon={d} projects={(snapshot?.projects ?? []).filter((p) => p.daemonId === d.id && !p.clone)} />
          ))}
        </>
      );
    case "tokens":
      return (
        <>
          <OrchestratorGithubTokens />
          <OrchestratorUpstreams />
          {online.map((d) => (
            <DaemonTokens key={d.id} daemon={d} />
          ))}
        </>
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
      <Text variant="bodyLarge" testID="settings-identity">
        {name ? t("settings.account.signedInAs", { name }) : t("settings.account.unknown")}
      </Text>
      <Button mode="outlined" icon="logout" onPress={() => void signOut()} accessibilityLabel={t("shell.signOut")}>
        {t("shell.signOut")}
      </Button>
    </View>
  );
}

function AppearanceSection() {
  const t = useT();
  const theme = usePreferences((s) => s.theme);
  const setTheme = usePreferences((s) => s.setTheme);
  return (
    <>
      <View style={{ gap: spacing.sm }}>
        <Text variant="titleMedium" accessibilityRole="header">
          {t("locale.picker.label")}
        </Text>
        <LocalePicker />
      </View>
      <View style={{ gap: spacing.sm }}>
        <Text variant="titleMedium" accessibilityRole="header">
          {t("settings.theme.label")}
        </Text>
        <ChoiceGroup
          testID="theme-choice"
          label={t("settings.theme.label")}
          value={theme}
          options={THEMES.map((value) => ({ value, label: t(`settings.theme.${value}` as MessageId) }))}
          onChange={setTheme}
          optionTestIDPrefix="theme-"
        />
      </View>
    </>
  );
}
