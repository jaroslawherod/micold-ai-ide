// Starting a session (#2061 FR-001, US1 scenario 1): a location on an online daemon and a kind, either
// one of the agent providers that daemon offers or Terminal. A refusal is shown translated and the
// form stays open; with no daemon online the form says so and cannot be sent.
import React, { useEffect, useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { Button, Dialog, Portal, Text } from "react-native-paper";
import type { LocationId, NewSessionKind, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { Choice } from "../../components/Choice";
import { useT } from "../../i18n/IntlProvider";
import { useRequest } from "../projects/useRequest";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { isStale } from "../sidebar/store";

const TERMINAL = "terminal";
/** Providers whose CLI the daemon can run as a structured session (micold-core `structured_args`). */
const STRUCTURED_PROVIDERS: ReadonlySet<string> = new Set(["claude_code"]);

export interface NewSessionDialogProps {
  visible: boolean;
  /** The location to preselect, when the user started from one. */
  locationId?: LocationId;
  onDismiss(): void;
  onCreated(id: SessionId): void;
}

export function NewSessionDialog({ visible, locationId, onDismiss, onCreated }: NewSessionDialogProps) {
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
  // The first location is checked by default and then pinned like a pick: a checked location never
  // moves to another one on its own (its daemon went offline, or a new worktree is not in the feed yet).
  const firstChoice = choices[0]?.location.id;
  useEffect(() => {
    if (picked === undefined && firstChoice !== undefined) setPicked(firstChoice);
  }, [picked, firstChoice]);
  const pending = picked !== undefined && picked === locationId && !snapshot?.locations.some((l) => l.id === picked);
  const choice = choices.find((c) => c.location.id === (picked ?? firstChoice));
  const daemon = choice?.project.daemonId;
  const [providers, setProviders] = useState<string[]>([]);
  const [kind, setKind] = useState<string>(TERMINAL);
  const [structured, setStructured] = useState(false);
  const offersStructured = STRUCTURED_PROVIDERS.has(kind);
  const { busy, failure, run } = useRequest();

  useEffect(() => {
    // Another daemon offers other providers: forget the old list and choice until it answers.
    setProviders([]);
    setKind(TERMINAL);
    setStructured(false);
    if (!visible || !daemon) return;
    let current = true;
    orchestrator.listProviders(daemon).then(
      (rows) => current && setProviders(rows),
      () => current && setProviders([]),
    );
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
    run(() => (offersStructured && structured ? orchestrator.createSession(where, chosen, { structured: true }) : orchestrator.createSession(where, chosen)), onCreated);
  };

  return (
    <Portal>
      <Dialog visible={visible} onDismiss={dismiss} testID="new-session-dialog" style={{ width: "100%", maxWidth: 560, alignSelf: "center" }}>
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
                <Text variant="labelLarge">{t("session.new.location")}</Text>
                <View accessibilityRole="radiogroup">
                  {choices.map(({ location, project }) => (
                    <Choice
                      key={location.id}
                      checked={location.id === choice?.location.id}
                      onPress={() => setPicked(location.id)}
                      label={t("session.new.locationOption", { project: project.name, name: location.name })}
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
          <Button onPress={dismiss} disabled={busy} accessibilityLabel={t("common.cancel")}>
            {t("common.cancel")}
          </Button>
          <Button onPress={start} disabled={!choice || busy} accessibilityLabel={t("session.new.start")}>
            {t("session.new.start")}
          </Button>
        </Dialog.Actions>
      </Dialog>
    </Portal>
  );
}
