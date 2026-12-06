// Starting a session (#2061 FR-001, US1 scenario 1): a location on an online daemon and a kind, either
// one of the agent providers that daemon offers or Terminal. A refusal is shown translated and the
// form stays open; with no daemon online the form says so and cannot be sent. It opens on the selected
// worktree, else the open session's, and on the daemon's default kind (2174 FR-010); a search box
// filters the locations (FR-011), and Start is its one filled button (FR-012). A structured session
// also offers its permission mode, Auto pre-selected and always sent; Bypass asks first (#2206 FR-012).
import React, { useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View } from "react-native";
import { Button, Dialog, Searchbar, Text, TextInput } from "react-native-paper";
import { AppDialog } from "../../components/AppDialog";
import type { DaemonId, Location, LocationId, NewSessionKind, PermissionMode, Project, ProjectId, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { Choice } from "../../components/Choice";
import { BypassConfirmDialog } from "./BypassConfirmDialog";
import { DEFAULT_PERMISSION_MODE, PERMISSION_MODES } from "./permissionModes";
import { useT } from "../../i18n/IntlProvider";
import { useRequest } from "../projects/useRequest";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { isStale } from "../sidebar/store";
import { locationTitle } from "../sidebar/worktreeLabel";
import type { Translator } from "../../i18n/translator";

const TERMINAL = "terminal";
/** Providers whose CLI the daemon can run as a structured session (micold-core `structured_args`). */
const STRUCTURED_PROVIDERS: ReadonlySet<string> = new Set(["claude_code"]);

/** Where a new worktree's first prompt is rendered: its daemon and project, and the title of the issue or ticket it was made from (#2061 M6c3). */
export interface FirstPromptSource {
  daemon: DaemonId;
  project: ProjectId;
  issueTitle?: string;
  /** The plain-text body of that issue, for `{issue_body}` (#2198). */
  issueBody?: string;
}

export interface NewSessionDialogProps {
  visible: boolean;
  /** The location the dialog is for (a worktree just created): checked, and waited for until the feed has it. */
  locationId?: LocationId;
  /** The location to check by default when its daemon is online (the selected worktree); else the open session's, else the first. */
  preferredLocationId?: LocationId;
  /** The session open in view: its worktree is preselected when no location is given. */
  openSession?: SessionId;
  /** Set for the worktree just created at `locationId`: an agent session there is offered a first prompt, prefilled from the daemon's default prompt template. */
  firstPrompt?: FirstPromptSource;
  onDismiss(): void;
  onCreated(id: SessionId): void;
}

/** Whether a location's project, worktree or branch name contains the query, ignoring case. */
function matchesLocation(query: string, project: Project, location: Location, t: Translator["t"]): boolean {
  const q = query.trim().toLowerCase();
  return q === "" || [project.name, location.name, locationTitle(location, t), location.branch].some((name) => name.toLowerCase().includes(q));
}

export function NewSessionDialog({ visible, locationId, preferredLocationId, openSession, firstPrompt, onDismiss, onCreated }: NewSessionDialogProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const choices = useMemo(() => {
    if (!snapshot) return [];
    const online = new Set(snapshot.daemons.filter((d) => d.status === "online" && !isStale(d.status, connection)).map((d) => d.id));
    return snapshot.locations.flatMap((location) => {
      const project = snapshot.projects.find((p) => p.id === location.projectId);
      return project && online.has(project.daemonId) ? [{ location, project }] : [];
    });
  }, [snapshot, connection]);
  const [picked, setPicked] = useState<string | undefined>(locationId);
  // The selected worktree, else the open session's, else the first location, among those online, is
  // checked by default and then pinned like a pick: a checked location never moves to another one on its
  // own (its daemon went offline, or a new worktree is not in the feed yet).
  const openLocation = snapshot?.sessions.find((s) => s.id === openSession)?.locationId;
  const firstChoice = [preferredLocationId, openLocation].map((id) => choices.find((c) => c.location.id === id)).find((c) => c)?.location.id ?? choices[0]?.location.id;
  useEffect(() => {
    if (picked === undefined && firstChoice !== undefined) setPicked(firstChoice);
  }, [picked, firstChoice]);
  const [query, setQuery] = useState("");
  const pending = picked !== undefined && picked === locationId && !snapshot?.locations.some((l) => l.id === picked);
  const choice = choices.find((c) => c.location.id === (picked ?? firstChoice));
  const matches = choices.filter((c) => matchesLocation(query, c.project, c.location, t));
  // The checked location stays listed, first, when the search hides it: Start goes where the user sees.
  const shown = choice && !matches.includes(choice) ? [choice, ...matches] : matches;
  const daemon = choice?.project.daemonId;
  const [providers, setProviders] = useState<string[]>([]);
  // The user's pick of kind wins; until then the daemon's default, when it offers it, else Terminal.
  const [pickedKind, setKind] = useState<string | undefined>(undefined);
  const [defaultKind, setDefaultKind] = useState<string | undefined>(undefined);
  // Start waits for the daemon's providers and settings, so it never starts Terminal in their place (FR-010).
  const [kindKnown, setKindKnown] = useState(false);
  const kind = pickedKind ?? (defaultKind && providers.includes(defaultKind) ? defaultKind : TERMINAL);
  // Checked by default: the structured transcript is the way sessions run for now (#2205).
  const [structured, setStructured] = useState(true);
  const offersStructured = STRUCTURED_PROVIDERS.has(kind);
  // The mode of a structured session: Auto until the user picks another, never Bypass unasked (FR-010).
  const [mode, setMode] = useState<PermissionMode>(DEFAULT_PERMISSION_MODE);
  const [confirmingBypass, setConfirmingBypass] = useState(false);
  const offersMode = offersStructured && structured;
  const { busy, failure, run } = useRequest();
  // The first prompt: the rendered template until the user types in the field, then theirs (1161 FR-007).
  const [prompt, setPrompt] = useState("");
  const edited = useRef(false);
  const { daemon: promptDaemon, project: promptProject, issueTitle, issueBody } = firstPrompt ?? {};
  // Only an agent's session in the new worktree itself takes it: a plain terminal runs a shell.
  const offersPrompt = firstPrompt !== undefined && kind !== TERMINAL && (picked ?? firstChoice) === locationId;

  useEffect(() => {
    if (!visible || !promptDaemon || !promptProject || !locationId) return;
    let current = true;
    // No template, or a failed render, leaves the field empty: it never stops the start (1161 FR-012).
    orchestrator.renderPromptTemplate(promptDaemon, promptProject, locationId, issueTitle, issueBody).then(
      (text) => current && !edited.current && setPrompt(text ?? ""),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [orchestrator, visible, promptDaemon, promptProject, locationId, issueTitle, issueBody]);

  useEffect(() => {
    // Another daemon offers other providers: forget the old list and choice until it answers.
    setProviders([]);
    setKind(undefined);
    setDefaultKind(undefined);
    setStructured(true);
    setMode(DEFAULT_PERMISSION_MODE);
    setConfirmingBypass(false);
    setKindKnown(false);
    if (!visible || !daemon) return;
    let current = true;
    const listed = orchestrator.listProviders(daemon).then(
      (rows) => current && setProviders(rows),
      () => current && setProviders([]),
    );
    // No answer, or no default, leaves Terminal (FR-010).
    const set = orchestrator.getSettings(daemon).then(
      (settings) => current && setDefaultKind(settings.defaultProvider || undefined),
      () => undefined,
    );
    void Promise.all([listed, set]).then(() => current && setKindKnown(true));
    return () => {
      current = false;
    };
  }, [orchestrator, daemon, visible]);

  // Closing while a start runs would drop the new session unopened.
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const start = () => {
    if (!choice) return;
    const chosen: NewSessionKind = kind === TERMINAL ? "terminal" : { provider: kind };
    const where = { daemon: choice.project.daemonId, project: choice.project.id, location: choice.location.id };
    // Exactly what the field holds; a blank one is no prompt (1161 FR-006, FR-007).
    const options = { ...(offersMode ? { structured: true, permissionMode: mode } : {}), ...(offersPrompt && prompt.trim() ? { prompt } : {}) };
    run(() => (Object.keys(options).length ? orchestrator.createSession(where, chosen, options) : orchestrator.createSession(where, chosen)), onCreated);
  };

  return (
    <>
    <AppDialog visible={visible} onDismiss={dismiss} busy={busy} testID="new-session-dialog">
      <Dialog.Title>{t("session.new.title")}</Dialog.Title>
      <Dialog.ScrollArea>
        <ScrollView style={{ maxHeight: 360 }}>
          {pending ? (
            <Text variant="bodyMedium">{t("session.new.waitingLocation")}</Text>
          ) : choices.length === 0 ? (
            <Text variant="bodyMedium">{t("session.new.noDaemon")}</Text>
          ) : !choice ? (
            <Text variant="bodyMedium">{t("session.new.locationGone")}</Text>
          ) : null}
          {choices.length > 0 ? (
            <>
              <Text variant="labelLarge">{t("session.new.kind")}</Text>
              <View accessibilityRole="radiogroup">
                <Choice checked={kind === TERMINAL} onPress={() => setKind(TERMINAL)} label={t("session.new.terminal")} />
                {providers.map((p) => (
                  <Choice key={p} checked={kind === p} onPress={() => setKind(p)} label={p} />
                ))}
              </View>
              {offersStructured ? (
                <View>
                  <Choice role="checkbox" checked={structured} onPress={() => setStructured((v) => !v)} label={t("session.new.structured")} />
                  <Text variant="bodySmall">{t("session.new.structuredHint")}</Text>
                </View>
              ) : null}
              {offersMode ? (
                <View testID="new-session-mode">
                  <Text variant="labelLarge">{t("mode.label")}</Text>
                  <View accessibilityRole="radiogroup" accessibilityLabel={t("mode.label")}>
                    {PERMISSION_MODES.map((m) => (
                      <View key={m.value}>
                        <Choice checked={mode === m.value} onPress={() => (m.bypass ? setConfirmingBypass(true) : setMode(m.value))} label={t(m.label)} />
                        <Text variant="bodySmall">{t(m.hint)}</Text>
                      </View>
                    ))}
                  </View>
                </View>
              ) : null}
              {offersPrompt ? (
                <View>
                  <TextInput
                    testID="new-session-first-prompt"
                    label={t("session.new.firstPrompt")}
                    accessibilityLabel={t("session.new.firstPrompt")}
                    value={prompt}
                    onChangeText={(next) => {
                      edited.current = true;
                      setPrompt(next);
                    }}
                    disabled={busy}
                    multiline
                    numberOfLines={4}
                  />
                  <Text variant="bodySmall">{t("session.new.firstPromptHint")}</Text>
                </View>
              ) : null}
              <Text variant="labelLarge">{t("session.new.location")}</Text>
              <Searchbar
                testID="new-session-location-search"
                placeholder={t("session.new.search")}
                accessibilityLabel={t("session.new.search")}
                value={query}
                onChangeText={setQuery}
                style={{ marginVertical: 4 }}
              />
              {matches.length === 0 ? <Text variant="bodyMedium">{t("session.new.noMatch")}</Text> : null}
              <View accessibilityRole="radiogroup">
                {shown.map(({ location, project }) => (
                  <Choice
                    key={location.id}
                    checked={location.id === choice?.location.id}
                    onPress={() => setPicked(location.id)}
                    label={t("session.new.locationOption", { project: project.name, name: locationTitle(location, t) })}
                  />
                ))}
              </View>
            </>
          ) : null}
          {failure ? (
            <Text accessibilityRole="alert" variant="bodySmall">
              {t(failure)}
            </Text>
          ) : null}
        </ScrollView>
      </Dialog.ScrollArea>
      <Dialog.Actions>
        <Button testID="new-session-cancel" mode="text" onPress={dismiss} disabled={busy} accessibilityLabel={t("common.cancel")}>
          {t("common.cancel")}
        </Button>
        <Button testID="new-session-start" mode="contained" onPress={start} disabled={!choice || !kindKnown || busy} accessibilityLabel={t("session.new.start")}>
          {t("session.new.start")}
        </Button>
      </Dialog.Actions>
    </AppDialog>
      {confirmingBypass ? (
        <BypassConfirmDialog
          onConfirm={() => {
            setMode("bypass");
            setConfirmingBypass(false);
          }}
          onCancel={() => setConfirmingBypass(false)}
        />
      ) : null}
    </>
  );
}
