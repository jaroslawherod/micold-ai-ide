// Each daemon's settings that Integrations and Tokens show (#2061 M5d, 2174 R6): the switches read from the
// daemon, each saved as it is flipped; a switch shows what the daemon answered, so a refused save
// (`io_failed`) leaves it where it was. The settings are read once per daemon, when Integrations is first shown
// (DaemonSettingsProvider, #3109). A daemon's other settings are changed through the client API only (#3074).
import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { View } from "react-native";
import { Switch } from "react-native-paper";
import type { Daemon, DaemonId, DaemonSettings, Project, SettingsChange } from "@micold/protocol";
import { AppText, ReadNote, SwitchRow } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { SettingsBlock, SettingsCard, SettingsColumns } from "../../ui/SettingsCard";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useShown } from "../../platform/shown";
import { useRequest } from "../../platform/api/useRequest";
import { DaemonGithubTokens } from "../trackers/HeldTokens";
import { InterruptedTasks } from "./InterruptedTasks";
import { JiraTokens } from "../trackers/JiraTokens";
import { LabelMappingEditor } from "../trackers/LabelMappingEditor";

type Switches = Extract<keyof SettingsChange, "pullRequests" | "githubIssues" | "jira">;
export const SWITCHES: readonly (readonly [Switches, MessageId])[] = [
  ["pullRequests", "settings.pullRequests"],
  ["githubIssues", "settings.githubIssues"],
  ["jira", "settings.jira"],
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

/** Reads each listed daemon's settings once, for what is below it; again when the daemon left the list and
 * came back, and after a failed read when the list changes or its place is shown again. */
export function DaemonSettingsProvider({ daemons, children }: { daemons: readonly DaemonId[]; children: ReactNode }) {
  const { orchestrator } = useApi();
  const [loaded, setLoaded] = useState<Record<string, Loaded>>({});
  const shown = useShown();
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
      // One that failed waits for its place to be shown; its reason then makes way for the new read.
      if (loaded[id]?.loadFailure) {
        if (!shown) continue;
        setLoaded((all) => Object.fromEntries(Object.entries(all).filter(([other]) => other !== id)));
      }
      const token = {};
      asked.current.set(id, token);
      // Only the latest read of a daemon still listed lands; a failed one is asked again on the next change or return.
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
  }, [orchestrator, key, shown]);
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

/** One daemon's part of a section: a card titled with the daemon's name. */
function DaemonCard({ daemon, section, testID, children }: { daemon: Daemon; section: MessageId; testID: string; children: ReactNode }) {
  const t = useT();
  return (
    <SettingsCard testID={testID} title={daemon.name} label={t("settings.card.inSection", { title: daemon.name, section: t(section) })}>
      {children}
    </SettingsCard>
  );
}

/** The integration switches, each saved as it is flipped. */
function IntegrationSwitches({ daemon, settings, onSaved }: { daemon: DaemonId; settings: DaemonSettings; onSaved(s: DaemonSettings): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const flip = (key: Switches, value: boolean) => run(() => orchestrator.updateSettings(daemon, { [key]: value }), onSaved);
  return (
    <>
      {SWITCHES.map(([key, label]) =>
        key === "pullRequests" ? (
          <View key={key}>
            <SwitchRow label={t(label)} caption={t("settings.pullRequestsHint")} value={settings[key]} disabled={busy} onChange={(v) => flip(key, v)} />
            {!settings.pullRequests ? (
              <AppText role="caption" tone="muted" testID="settings-pr-off">
                {t("review.prOff")}
              </AppText>
            ) : null}
          </View>
        ) : (
          <View key={key} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
            <View style={{ flex: 1 }}>
              <AppText>{t(label)}</AppText>
            </View>
            <Switch value={settings[key]} disabled={busy} onValueChange={(v) => flip(key, v)} accessibilityLabel={t(label)} />
          </View>
        ),
      )}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("settings.saveFailed", { reason: t(failure) })}
        </AppText>
      ) : null}
    </>
  );
}

/** Settings › Integrations, one daemon: its integration switches, issue label mapping and Jira tokens. */
export function IntegrationsSettings({ daemon, projects }: { daemon: Daemon; projects: Project[] }) {
  const t = useT();
  const { settings, loadFailure, onSaved } = useDaemonSettings(daemon.id);
  return (
    <DaemonCard testID={`settings-integrations-${daemon.id}`} section="settings.section.integrations" daemon={daemon}>
      <ReadNote read={{ value: settings, failure: loadFailure ?? null, loading: false }} name={t("settings.section.integrations")} testID={`settings-daemon-${daemon.id}`} />
      <SettingsColumns>
        {settings ? (
          <SettingsBlock key="switches">
            <IntegrationSwitches daemon={daemon.id} settings={settings} onSaved={onSaved} />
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
