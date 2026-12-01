// Starting a session (#2061 FR-001, US1 scenario 1): a location on an online daemon and a kind, either
// one of the agent providers that daemon offers or Terminal. A refusal is shown translated and the
// form stays open; with no daemon online the form says so and cannot be sent.
import React, { useEffect, useMemo, useState } from "react";
import { Pressable, ScrollView, View } from "react-native";
import { Button, Dialog, Portal, Text, useTheme } from "react-native-paper";
import type { LocationId, NewSessionKind, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { errorKeyOf } from "./errors";

const TERMINAL = "terminal";
/** Providers whose CLI the daemon can run as a structured session (micold-core `structured_args`). */
const STRUCTURED_PROVIDERS: ReadonlySet<string> = new Set(["claude_code"]);

/** One option of a single choice: a radio with its label. */
function Choice({ label, checked, onPress }: { label: string; checked: boolean; onPress(): void }) {
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityLabel={label}
      accessibilityState={{ checked }}
      onPress={onPress}
      style={{ flexDirection: "row", gap: spacing.sm, paddingVertical: spacing.xs }}
    >
      <Text style={{ color: theme.colors.primary }}>{checked ? "◉" : "○"}</Text>
      <Text variant="bodyMedium">{label}</Text>
    </Pressable>
  );
}

/** A yes/no option: a checkbox with its label. */
function Toggle({ label, checked, onPress }: { label: string; checked: boolean; onPress(): void }) {
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="checkbox"
      accessibilityLabel={label}
      accessibilityState={{ checked }}
      onPress={onPress}
      style={{ flexDirection: "row", gap: spacing.sm, paddingVertical: spacing.xs }}
    >
      <Text style={{ color: theme.colors.primary }}>{checked ? "☑" : "☐"}</Text>
      <Text variant="bodyMedium">{label}</Text>
    </Pressable>
  );
}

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
  const choices = useMemo(() => {
    if (!snapshot) return [];
    const online = new Set(snapshot.daemons.filter((d) => d.status === "online").map((d) => d.id));
    return snapshot.locations.flatMap((location) => {
      const project = snapshot.projects.find((p) => p.id === location.projectId);
      return project && online.has(project.daemonId) ? [{ location, project }] : [];
    });
  }, [snapshot]);
  const [picked, setPicked] = useState<string | undefined>(locationId);
  const choice = choices.find((c) => c.location.id === picked) ?? choices[0];
  const daemon = choice?.project.daemonId;
  const [providers, setProviders] = useState<string[]>([]);
  const [kind, setKind] = useState<string>(TERMINAL);
  const [structured, setStructured] = useState(false);
  const offersStructured = STRUCTURED_PROVIDERS.has(kind);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);

  useEffect(() => {
    // Another daemon offers other providers: forget the old list and choice until it answers.
    setProviders([]);
    setKind(TERMINAL);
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

  const start = () => {
    if (!choice) return;
    const chosen: NewSessionKind = kind === TERMINAL ? "terminal" : { provider: kind };
    const where = { daemon: choice.project.daemonId, project: choice.project.id, location: choice.location.id };
    setBusy(true);
    setFailure(null);
    const created = offersStructured && structured ? orchestrator.createSession(where, chosen, { structured: true }) : orchestrator.createSession(where, chosen);
    created.then(
      (id) => {
        setBusy(false);
        onCreated(id);
      },
      (err: unknown) => {
        setBusy(false);
        setFailure(errorKeyOf(err));
      },
    );
  };

  return (
    <Portal>
      <Dialog visible={visible} onDismiss={onDismiss} testID="new-session-dialog" style={{ width: "100%", maxWidth: 560, alignSelf: "center" }}>
        <Dialog.Title>{t("session.new.title")}</Dialog.Title>
        <Dialog.ScrollArea>
          <ScrollView style={{ maxHeight: 360 }}>
            {choice ? null : <Text variant="bodyMedium">{t("session.new.noDaemon")}</Text>}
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
                    <Toggle checked={structured} onPress={() => setStructured((v) => !v)} label={t("session.new.structured")} />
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
          <Button onPress={onDismiss} accessibilityLabel={t("common.cancel")}>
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
