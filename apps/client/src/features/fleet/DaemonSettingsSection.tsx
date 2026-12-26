// Each daemon's settings (#2061 M5d), split by Settings section (2174 R6): the switches read from the
// daemon, each saved as it is flipped; a switch shows what the daemon answered, so a refused save
// (`io_failed`) leaves it where it was. Every switch belongs to one section, Daemons or Integrations,
// and the settings are read once per daemon for the whole page (DaemonSettingsProvider).
import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { View } from "react-native";
import { Switch } from "react-native-paper";
import type { Daemon, DaemonId, DaemonSettings, Project, SettingsChange } from "@micold/protocol";
import { AppText } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { SettingsBlock, SettingsCard, SettingsColumns } from "../../ui/SettingsCard";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useRequest } from "../../platform/api/useRequest";
import { EnvIncludeSettings } from "../workspaces/EnvIncludeSettings";
import { DaemonGithubTokens } from "../trackers/HeldTokens";
import { InterruptedTasks } from "./InterruptedTasks";
import { JiraTokens } from "../trackers/JiraTokens";
import { LabelMappingEditor } from "../trackers/LabelMappingEditor";
import { PromptTemplateField } from "../sessions/PromptTemplateField";
import { StartupScript } from "./StartupScript";
import { DaemonEnvAllowlist } from "../workspaces/DaemonEnvAllowlist";

type Switches = Exclude<keyof SettingsChange, "defaultPromptTemplate" | "envIncludeEnabled" | "envIncludeScriptPath" | "envIncludeTimeoutSecs">;
type SwitchSection = "daemons" | "integrations";
export const SWITCHES: readonly (readonly [Switches, MessageId, SwitchSection])[] = [
  ["pullRequests", "settings.pullRequests", "integrations"],
  ["githubIssues", "settings.githubIssues", "integrations"],
  ["jira", "settings.jira", "integrations"],
  ["worktreeGuard", "settings.worktreeGuard", "daemons"],
  ["notifications", "settings.notifications", "daemons"],
  ["saveTerminalHistory", "settings.saveTerminalHistory", "daemons"],
];

interface Loaded {
  settings?: DaemonSettings;
  loadFailure?: MessageId;
}

interface DaemonSettingsContext {
  loaded: Readonly<Record<string, Loaded>>;
  save(daemon: DaemonId, settings: DaemonSettings): void;
}

const Context = createContext<DaemonSettingsContext | null>(null);

/** Reads each listed daemon's settings once, for every section of the page below it; again after a
 * failed read, or when the daemon left the list and came back. */
export function DaemonSettingsProvider({ daemons, children }: { daemons: readonly DaemonId[]; children: ReactNode }) {
  const { orchestrator } = useApi();
  const [loaded, setLoaded] = useState<Record<string, Loaded>>({});
  const asked = useRef(new Map<string, object>());
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const key = daemons.join("|");
  useEffect(() => {
    // A daemon that left the list (went offline) is read again when it comes back.
    const listed = new Set<string>(daemons);
    const gone = [...asked.current.keys()].filter((id) => !listed.has(id));
    if (gone.length > 0) {
      for (const id of gone) asked.current.delete(id);
      setLoaded((all) => Object.fromEntries(Object.entries(all).filter(([id]) => listed.has(id))));
    }
    for (const id of daemons) {
      if (asked.current.has(id)) continue;
      const token = {};
      asked.current.set(id, token);
      // Only the latest read of a daemon still listed lands; a failed one is asked again on the next change.
      const current = () => mounted.current && asked.current.get(id) === token;
      orchestrator.getSettings(id).then(
        (settings) => current() && setLoaded((all) => ({ ...all, [id]: { settings } })),
        (err: unknown) => {
          if (!current()) return;
          asked.current.delete(id);
          setLoaded((all) => ({ ...all, [id]: { loadFailure: errorKeyOf(err) } }));
        },
      );
    }
    // `key` names the daemons; the array itself is new on every render.
  }, [orchestrator, key]);
  const save = useCallback((daemon: DaemonId, settings: DaemonSettings) => setLoaded((all) => ({ ...all, [daemon]: { settings } })), []);
  const value = useMemo(() => ({ loaded, save }), [loaded, save]);
  return <Context.Provider value={value}>{children}</Context.Provider>;
}

function useDaemonSettings(daemon: DaemonId): Loaded & { onSaved(settings: DaemonSettings): void } {
  const context = useContext(Context);
  if (!context) throw new Error("useDaemonSettings needs a DaemonSettingsProvider above it");
  const { save } = context;
  const onSaved = useCallback((s: DaemonSettings) => save(daemon, s), [save, daemon]);
  return { ...context.loaded[daemon], onSaved };
}

/** One daemon's part of a section: a card titled with the daemon's name, and why its settings are missing. */
function DaemonCard({ daemon, section, loadFailure, testID, children }: { daemon: Daemon; section: MessageId; loadFailure?: MessageId; testID: string; children: ReactNode }) {
  const t = useT();
  return (
    <SettingsCard testID={testID} title={daemon.name} label={t("settings.card.inSection", { title: daemon.name, section: t(section) })}>
      {loadFailure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </AppText>
      ) : null}
      {children}
    </SettingsCard>
  );
}

/** The switches of one section, each saved as it is flipped. */
function SectionSwitches({ daemon, section, settings, onSaved }: { daemon: DaemonId; section: SwitchSection; settings: DaemonSettings; onSaved(s: DaemonSettings): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const flip = (key: Switches, value: boolean) => run(() => orchestrator.updateSettings(daemon, { [key]: value }), onSaved);
  return (
    <>
      {SWITCHES.filter(([, , home]) => home === section).map(([key, label]) => (
        <View key={key} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <View style={{ flex: 1 }}>
            <AppText>
              {t(label)}
            </AppText>
          </View>
          {key === "pullRequests" && !settings.pullRequests ? (
            <AppText role="caption" tone="muted" testID="settings-pr-off">
              {t("review.prOff")}
            </AppText>
          ) : null}
          <Switch value={settings[key]} disabled={busy} onValueChange={(v) => flip(key, v)} accessibilityLabel={t(label)} />
        </View>
      ))}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("settings.saveFailed", { reason: t(failure) })}
        </AppText>
      ) : null}
    </>
  );
}

/** Settings › Daemons, one daemon: its switches, default provider, prompt template, environment include and start script. */
export function DaemonsSettings({ daemon }: { daemon: Daemon }) {
  const t = useT();
  const { settings, loadFailure, onSaved } = useDaemonSettings(daemon.id);
  return (
    <DaemonCard testID={`settings-daemons-${daemon.id}`} section="settings.daemons.title" daemon={daemon} loadFailure={loadFailure}>
      <SettingsColumns>
        {settings ? (
          <SettingsBlock key="switches">
            <SectionSwitches daemon={daemon.id} section="daemons" settings={settings} onSaved={onSaved} />
            <AppText role="caption" tone="muted">
              {t("settings.defaultProvider", { provider: settings.defaultProvider })}
            </AppText>
          </SettingsBlock>
        ) : null}
        {settings ? (
          <SettingsBlock key="template">
            <PromptTemplateField daemon={daemon.id} saved={settings.defaultPromptTemplate} onSaved={onSaved} />
          </SettingsBlock>
        ) : null}
        {settings ? (
          <SettingsBlock key="env-include">
            <EnvIncludeSettings daemon={daemon.id} settings={settings} onSaved={onSaved} />
          </SettingsBlock>
        ) : null}
        <SettingsBlock key={`startup-${daemon.id}`}>
          <StartupScript daemon={daemon.id} />
        </SettingsBlock>
        <SettingsBlock key={`env-${daemon.id}`}>
          <DaemonEnvAllowlist daemon={daemon.id} name={daemon.name} />
        </SettingsBlock>
      </SettingsColumns>
    </DaemonCard>
  );
}

/** Settings › Integrations, one daemon: its integration switches, issue label mapping and Jira tokens. */
export function IntegrationsSettings({ daemon, projects }: { daemon: Daemon; projects: Project[] }) {
  const { settings, loadFailure, onSaved } = useDaemonSettings(daemon.id);
  return (
    <DaemonCard testID={`settings-integrations-${daemon.id}`} section="settings.section.integrations" daemon={daemon} loadFailure={loadFailure}>
      <SettingsColumns>
        {settings ? (
          <SettingsBlock key="switches">
            <SectionSwitches daemon={daemon.id} section="integrations" settings={settings} onSaved={onSaved} />
          </SettingsBlock>
        ) : null}
        <SettingsBlock key="labels">
          <LabelMappingEditor daemon={daemon.id} />
        </SettingsBlock>
        {settings?.jira ? (
          <SettingsBlock key="jira">
            <JiraTokens daemon={daemon.id} projects={projects} />
          </SettingsBlock>
        ) : null}
      </SettingsColumns>
    </DaemonCard>
  );
}

/** Settings › Tokens, one daemon: its GitHub token. */
export function DaemonTokens({ daemon }: { daemon: Daemon }) {
  return (
    <DaemonCard testID={`settings-tokens-${daemon.id}`} section="settings.section.tokens" daemon={daemon}>
      <DaemonGithubTokens daemon={daemon.id} />
      <InterruptedTasks daemon={daemon.id} />
    </DaemonCard>
  );
}
