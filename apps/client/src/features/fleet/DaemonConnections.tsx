// The daemons this orchestrator knows (#2061 M5g3a, ledger D12): each with what the registry holds of
// it, a reconnect (the orchestrator ends the link and the daemon dials again) and, for one that is
// not linked, forget (it leaves the registry; a daemon that still runs links again by itself).
// Adding a daemon is M5g3b. The rows come from the feed; the details are read again whenever a
// daemon appears, goes or changes status, because the last answer is not in the feed. The daemons
// come in as a prop. The last-seen time is relative, the full time in its tooltip (2174 FR-017).
import React, { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import { CLAUDE_STATE_CAPABILITY, type Daemon, type DaemonDetail } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { SettingsCard } from "../../ui/SettingsCard";
import { RelativeTime } from "../../ui/RelativeTime";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useRequest } from "../../platform/api/useRequest";
import { statusLabel } from "./daemonStatus";
import { useNow } from "../../platform/useNow";
import { ClaudeStateLine } from "../sessions/ClaudeStateLine";
import { EnrollmentTokens, useEnrollment } from "../access/EnrollmentTokens";

// A certificate renews two thirds into its lifetime (24 h by default): the last 8 h of a valid one
// show "renewing", a hint from the expiry only (#1729 FR-022), never a stored state.
const RENEWING_WINDOW_SECS = 8 * 3600;
const REVOKE_REASON = "revoked in the web client";

export function DaemonConnections({ daemons }: { daemons: readonly Daemon[] }) {
  const t = useT();
  const { orchestrator } = useApi();
  // What the details must be read again for: the ids and statuses the feed shows.
  const key = useMemo(() => daemons.map((d) => `${d.id}:${d.status}`).join("|"), [daemons]);
  const [details, setDetails] = useState<DaemonDetail[]>([]);
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const [round, setRound] = useState(0);
  const enrollment = useEnrollment(key);
  const canRevoke = enrollment.status === "ready";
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
  }, [orchestrator, key, round]);
  // The feed's list decides which daemons exist; the details only add to it.
  const rows = daemons.map((d) => ({ daemon: d, detail: details.find((x) => x.id === d.id) }));
  return (
    <SettingsCard testID="settings-daemons" title={t("settings.daemons.connections")}>
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.daemons.loadFailed", { reason: t(loadFailure) })}
        </Text>
      ) : null}
      {rows.length === 0 ? <Text variant="bodyMedium">{t("settings.daemons.none")}</Text> : null}
      {rows.map(({ daemon, detail }) => (
        <DaemonRow key={daemon.id} daemon={daemon} detail={detail} canRevoke={canRevoke} onRevoked={() => setRound((n) => n + 1)} />
      ))}
      <EnrollmentTokens enrollment={enrollment} />
    </SettingsCard>
  );
}

function DaemonRow({ daemon, detail, canRevoke, onRevoked }: { daemon: Daemon; detail: DaemonDetail | undefined; canRevoke: boolean; onRevoked(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const [confirming, setConfirming] = useState(false);
  const [revoking, setRevoking] = useState(false);
  const cert = detail?.cert;
  const { formatDateTime } = useTranslator();
  const now = useNow() / 1000;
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
        {canRevoke && cert && cert.state !== "revoked" ? (
          <Button compact disabled={busy} onPress={() => setRevoking(true)} accessibilityLabel={t("settings.daemons.revoke", { name: daemon.name })}>
            {t("common.revoke")}
          </Button>
        ) : null}
      </View>
      {cert ? (
        <Text variant="bodySmall" testID={`daemon-cert-${daemon.id}`}>
          {certLine(t, cert, now, formatDateTime)}
        </Text>
      ) : null}
      {detail ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, flexWrap: "wrap" }}>
          <Text variant="bodySmall">{t("settings.daemons.details", { kind: detail.kind === "kubernetes" ? detail.kind : t("settings.daemons.unsupportedKind", { kind: detail.kind }), version: detail.protocolVersion })} ·</Text>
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
      {detail ? <ClaudeStateLine daemon={daemon.id} name={daemon.name} report={detail.claudeState} online={online} canCheck={detail.capabilities.includes(CLAUDE_STATE_CAPABILITY)} /> : null}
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
      {revoking ? (
        <View testID={`daemon-revoke-confirm-${daemon.id}`} style={{ gap: spacing.xs }}>
          <Text variant="bodyMedium">{t("settings.daemons.revokeBody", { name: daemon.name })}</Text>
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <Button compact disabled={busy} onPress={() => run(() => orchestrator.revokeDaemon(daemon.id, REVOKE_REASON), () => (setRevoking(false), onRevoked()))} accessibilityLabel={t("settings.daemons.revokeConfirm")}>
              {t("settings.daemons.revokeConfirm")}
            </Button>
            <Button compact disabled={busy} onPress={() => setRevoking(false)} accessibilityLabel={t("common.cancel")}>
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

type Translate = ReturnType<typeof useT>;

function certLine(t: Translate, cert: NonNullable<DaemonDetail["cert"]>, now: number, formatDateTime: (date: Date) => string): string {
  if (cert.state === "revoked") return t("settings.daemons.cert.revoked");
  if (cert.state === "expired") return t("settings.daemons.cert.expired");
  const until = cert.expiresAt === undefined ? "" : formatDateTime(new Date(cert.expiresAt * 1000));
  const renewing = cert.expiresAt !== undefined && cert.expiresAt > now && cert.expiresAt - now <= RENEWING_WINDOW_SECS;
  return t("settings.daemons.cert.valid", { time: until }) + (renewing ? ` · ${t("settings.daemons.cert.renewing")}` : "");
}
