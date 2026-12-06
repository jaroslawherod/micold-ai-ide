// The daemons this orchestrator knows (#2061 M5g3a, ledger D12): each with what the registry holds of
// it, a reconnect (the orchestrator ends the link and the daemon dials again) and, for one that is
// not linked, forget (it leaves the registry; a daemon that still runs links again by itself).
// Adding a daemon is M5g3b. The rows come from the feed; the details are read again whenever a
// daemon appears, goes or changes status, because the last answer is not in the feed. The daemons
// come in as a prop. The last-seen time is relative, the full time in its tooltip (2174 FR-017).
import React, { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import type { Daemon, DaemonDetail } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { RelativeTime } from "../../components/RelativeTime";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";
import { useRequest } from "../projects/useRequest";
import { statusLabel } from "../sidebar/daemonStatus";

export function DaemonConnections({ daemons }: { daemons: readonly Daemon[] }) {
  const t = useT();
  const { orchestrator } = useApi();
  // What the details must be read again for: the ids and statuses the feed shows.
  const key = useMemo(() => daemons.map((d) => `${d.id}:${d.status}`).join("|"), [daemons]);
  const [details, setDetails] = useState<DaemonDetail[]>([]);
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  useEffect(() => {
    let current = true;
    orchestrator.listDaemonDetails().then(
      (rows) => {
        if (!current) return;
        setLoadFailure(null);
        setDetails(rows);
      },
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, key]);
  // The feed's list decides which daemons exist; the details only add to it.
  const rows = daemons.map((d) => ({ daemon: d, detail: details.find((x) => x.id === d.id) }));
  return (
    <View testID="settings-daemons" style={{ gap: spacing.sm }}>
      <Text variant="titleMedium" accessibilityRole="header">
        {t("settings.daemons.title")}
      </Text>
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.daemons.loadFailed", { reason: t(loadFailure) })}
        </Text>
      ) : null}
      {rows.length === 0 ? <Text variant="bodyMedium">{t("settings.daemons.none")}</Text> : null}
      {rows.map(({ daemon, detail }) => (
        <DaemonRow key={daemon.id} daemon={daemon} detail={detail} />
      ))}
    </View>
  );
}

function DaemonRow({ daemon, detail }: { daemon: Daemon; detail: DaemonDetail | undefined }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const [confirming, setConfirming] = useState(false);
  // The owner has dismissed the upgrade notice: the orchestrator forgot it, and this row stops showing it.
  const [noticeSeen, setNoticeSeen] = useState(false);
  const online = daemon.status === "online";
  return (
    <View testID={`daemon-row-${daemon.id}`} style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        <Text variant="bodyLarge">{daemon.name}</Text>
        <Text variant="labelMedium" testID={`daemon-status-${daemon.id}`}>
          {t(statusLabel(daemon.status))}
        </Text>
        <Button compact disabled={busy || !online} onPress={() => run(() => orchestrator.reconnectDaemon(daemon.id), () => undefined)} accessibilityLabel={t("settings.daemons.reconnect")}>
          {t("settings.daemons.reconnect")}
        </Button>
        <Button compact disabled={busy || online} onPress={() => setConfirming(true)} accessibilityLabel={t("common.forget")}>
          {t("common.forget")}
        </Button>
      </View>
      {detail ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, flexWrap: "wrap" }}>
          <Text variant="bodySmall">{t("settings.daemons.details", { kind: detail.kind, version: detail.protocolVersion })} ·</Text>
          {detail.lastSeen ? (
            <>
              <Text variant="bodySmall">{t("settings.daemons.lastSeen")}</Text>
              <RelativeTime at={detail.lastSeen * 1000} testID={`daemon-last-seen-${daemon.id}`} />
            </>
          ) : (
            <Text variant="bodySmall">{t("settings.daemons.neverSeen")}</Text>
          )}
        </View>
      ) : null}
      {detail?.envNotice?.length && !noticeSeen ? (
        <View style={{ gap: spacing.xs }}>
          <Text testID={`daemon-env-notice-${daemon.id}`} accessibilityRole="alert" variant="bodySmall">
            {t("settings.daemons.envNotice", { names: detail.envNotice.join(", ") })}
          </Text>
          <View style={{ flexDirection: "row" }}>
            <Button compact disabled={busy} onPress={() => run(() => orchestrator.dismissEnvNotice(daemon.id), () => setNoticeSeen(true))} accessibilityLabel={t("settings.daemons.envNoticeDismiss", { name: daemon.name })}>
              {t("settings.daemons.envNoticeDismiss", { name: daemon.name })}
            </Button>
          </View>
        </View>
      ) : null}
      {confirming ? (
        <View testID={`daemon-forget-confirm-${daemon.id}`} style={{ gap: spacing.xs }}>
          <Text variant="bodyMedium">{t("settings.daemons.forgetBody", { name: daemon.name })}</Text>
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <Button compact disabled={busy} onPress={() => run(() => orchestrator.forgetDaemon(daemon.id), () => setConfirming(false))} accessibilityLabel={t("settings.daemons.forgetAction")}>
              {t("settings.daemons.forgetAction")}
            </Button>
            <Button compact disabled={busy} onPress={() => setConfirming(false)} accessibilityLabel={t("common.cancel")}>
              {t("common.cancel")}
            </Button>
          </View>
        </View>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
    </View>
  );
}
