// A daemon's start script (#2061 M6a3): the line its configuration file resolved it to, and how this
// start's run of it went. Read only: the script is a file on the daemon's machine and the web
// reaches no file there. The output is the daemon's, shown for a run that went wrong only.
import React, { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import type { DaemonId, DaemonStartup, StartupReason, StartupRun } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";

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
  useEffect(() => {
    setStartup(undefined);
    return load();
  }, [load]);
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
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button compact onPress={load} accessibilityLabel={t("settings.startup.refresh")}>
          {t("settings.startup.refresh")}
        </Button>
      </View>
    </View>
  );
}
