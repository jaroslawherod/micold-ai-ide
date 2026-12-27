// A daemon's start script (#2061 M6a3): the line its configuration file resolved it to, and how this
// start's run of it went. The output is the daemon's, shown for a run that went wrong only. Edit
// (#2061 M6a3b) opens the form; the daemon writes its own file and the restart note says when the
// change applies. A container or pod daemon, or one with no configuration file, stays read only.
import React, { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import type { DaemonId, DaemonStartup, DaemonStartupScript, StartupReason, StartupRun } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useRequest } from "../../platform/api/useRequest";
import { StartupScriptForm } from "./StartupScriptForm";

const OUTCOMES: Record<StartupRun["outcome"], MessageId> = {
  ok: "settings.startup.outcome.ok",
  skipped: "settings.startup.outcome.skipped",
  warned: "settings.startup.outcome.warned",
  failed: "settings.startup.outcome.failed",
};
const REASONS: Record<StartupReason["kind"], MessageId> = {
  exit: "settings.startup.reason.exit",
  signal: "settings.startup.reason.signal",
  timeout: "settings.startup.reason.timeout",
  spawn: "settings.startup.reason.spawn",
  file_missing: "settings.startup.reason.fileMissing",
};

export function StartupScript({ daemon }: { daemon: DaemonId }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [startup, setStartup] = useState<DaemonStartup | undefined>();
  const [failure, setFailure] = useState<MessageId | null>(null);
  // The script as it is edited, read when Edit is pressed (the inline text is not sent before).
  const [editing, setEditing] = useState<DaemonStartupScript | null>(null);
  // Whether the daemon lets its script be edited: unknown (undefined) until it has said, and Edit waits for it (#2198 FR-008).
  const [editable, setEditable] = useState<boolean | undefined>();
  const opening = useRequest();
  const load = useCallback(() => {
    let current = true;
    setFailure(null);
    orchestrator.getStartup(daemon).then(
      (s) => current && setStartup(s),
      (err: unknown) => current && setFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon]);
  // A failed read leaves Edit offered: pressing it reads again and says why it cannot (#2198 FR-008).
  const checkEditable = useCallback(() => {
    let current = true;
    orchestrator.getStartupScript(daemon).then(
      (s) => current && setEditable(s.editable),
      () => current && setEditable(true),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon]);
  const refresh = () => {
    load();
    checkEditable();
  };
  useEffect(() => {
    setStartup(undefined);
    setEditing(null);
    setEditable(undefined);
    const stopCheck = checkEditable();
    const stop = load();
    return () => {
      stopCheck();
      stop();
    };
  }, [load, checkEditable]);
  // The section keys this group by daemon, so an answer for another daemon never lands here.
  const edit = () =>
    opening.run(
      () => orchestrator.getStartupScript(daemon),
      (s) => {
        setEditable(s.editable);
        setEditing(s.editable ? s : null);
      },
    );
  const saved = () => {
    setEditing(null);
    load();
  };
  const last = startup?.last;
  const reason = last?.reason ? t(REASONS[last.reason.kind], { detail: last.reason.detail ?? "" }) : null;
  return (
    <View testID={`settings-startup-${daemon}`} style={{ gap: spacing.xs }}>
      <Text variant="titleSmall">{t("settings.startup.title")}</Text>
      <Text variant="bodySmall">{t("settings.startup.hint")}</Text>
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.startup.loadFailed", { reason: t(failure) })}
        </Text>
      ) : null}
      {startup && !startup.configured ? <Text variant="bodyMedium">{t("settings.startup.none")}</Text> : null}
      {startup?.policy ? (
        <Text variant="bodySmall" selectable testID={`startup-policy-${daemon}`}>
          {startup.policy}
        </Text>
      ) : null}
      {startup?.configured && !last ? <Text variant="bodyMedium">{t("settings.startup.neverRan")}</Text> : null}
      {last ? (
        <Text variant="bodyMedium" testID={`startup-last-${daemon}`}>
          {t("settings.startup.last", { outcome: t(OUTCOMES[last.outcome]), reason: reason ? ` (${reason})` : "", time: new Date(last.finishedAt * 1000).toLocaleString() })}
        </Text>
      ) : null}
      {last && last.output.length > 0 ? (
        <View style={{ gap: 2 }}>
          <Text variant="labelSmall">{t("settings.startup.output")}</Text>
          <Text variant="bodySmall" selectable testID={`startup-output-${daemon}`} style={{ fontFamily: "monospace" }}>
            {last.output.join("\n")}
          </Text>
        </View>
      ) : null}
      {startup?.restartNeeded ? (
        <Text variant="bodySmall" testID={`startup-restart-${daemon}`}>
          {t("settings.startup.restartNeeded")}
        </Text>
      ) : null}
      {editable === false ? (
        <Text variant="bodySmall" testID={`startup-read-only-${daemon}`}>
          {t("settings.startup.notEditable")}
        </Text>
      ) : null}
      {opening.failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.startup.loadFailed", { reason: t(opening.failure) })}
        </Text>
      ) : null}
      {editing ? (
        <StartupScriptForm daemon={daemon} initial={editing.script} onDone={saved} onCancel={() => setEditing(null)} />
      ) : (
        <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.xs }}>
          <Button compact onPress={refresh} accessibilityLabel={t("settings.startup.refresh")}>
            {t("settings.startup.refresh")}
          </Button>
          {editable === true ? (
            <Button compact disabled={opening.busy} onPress={edit} accessibilityLabel={t("settings.startup.edit")}>
              {t("settings.startup.edit")}
            </Button>
          ) : null}
        </View>
      )}
    </View>
  );
}
