// Provisioned daemons in Settings > Daemons (#1957 US1): the orchestrator creates, starts and stops
// them. The rows and a start's progress come from the snapshot (FR-008), so a reload or a second
// browser shows the same; an owner adds, starts, stops, replaces and removes, anyone else only reads.
// A standing daemon is not here: it keeps forget and revoke in DaemonConnections (US3).
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import type { ProvisionedSummary, ProvisionerKind } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useCallerRole } from "../../api/useMayChange";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { OverflowMenu } from "../../components/OverflowMenu";
import { SettingsCard } from "../../components/SettingsCard";
import { StepProgress } from "../../components/StepProgress";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { useRequest } from "../projects/useRequest";
import { AddDaemonDialog } from "./AddDaemonDialog";

const STEPS = ["create_secrets", "create_volume", "create_pod", "await_pod", "await_link", "version_check"] as const;

type Pending = { kind: "stop"; row: ProvisionedSummary; sessions: string[] } | { kind: "remove"; row: ProvisionedSummary; items: string[] };

export function ProvisionedDaemons() {
  const t = useT();
  const { orchestrator } = useApi();
  const owner = useCallerRole() === "owner";
  const rows = useSnapshot((s) => s.snapshot?.provisioned) ?? [];
  const [kinds, setKinds] = useState<ProvisionerKind[] | null>(null);
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const [adding, setAdding] = useState(false);
  useEffect(() => {
    let current = true;
    orchestrator.listProvisioners().then(
      (k) => current && (setKinds(k), setLoadFailure(null)),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator]);
  const offered = (kinds ?? []).filter((k) => k.offered);
  const reason = (kinds ?? []).find((k) => !k.offered)?.reason;
  // Nothing to show on an orchestrator that offers none and holds none.
  if (kinds !== null && offered.length === 0 && rows.length === 0 && !loadFailure) {
    return (
      <SettingsCard testID="provisioned-daemons" title={t("provisioned.title")}>
        <Text variant="bodyMedium" testID="provisioned-unavailable">
          {reason ? t("provisioned.unavailable", { reason }) : t("provisioned.unavailableNoReason")}
        </Text>
      </SettingsCard>
    );
  }
  return (
    <SettingsCard testID="provisioned-daemons" title={t("provisioned.title")}>
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("provisioned.loadFailed", { reason: t(loadFailure) })}
        </Text>
      ) : null}
      {kinds !== null && offered.length === 0 ? (
        <Text variant="bodySmall" testID="provisioned-unavailable">
          {reason ? t("provisioned.unavailable", { reason }) : t("provisioned.unavailableNoReason")}
        </Text>
      ) : null}
      {rows.length === 0 ? <Text variant="bodyMedium">{t("provisioned.none")}</Text> : null}
      {rows.map((row) => (
        <ProvisionedRow key={row.id} row={row} owner={owner} kindOffered={offered.some((k) => k.kind === row.kind)} />
      ))}
      {owner && offered.length > 0 ? (
        <View style={{ flexDirection: "row" }}>
          <Button mode="outlined" onPress={() => setAdding(true)} accessibilityLabel={t("provisioned.add")}>
            {t("provisioned.add")}
          </Button>
        </View>
      ) : null}
      {adding ? <AddDaemonDialog kinds={offered} onClose={() => setAdding(false)} /> : null}
    </SettingsCard>
  );
}

const STEP_KEYS: Record<string, MessageId> = {
  create_secrets: "provisioned.step.createSecrets",
  create_volume: "provisioned.step.createVolume",
  create_pod: "provisioned.step.createPod",
  await_pod: "provisioned.step.awaitPod",
  await_link: "provisioned.step.awaitLink",
  version_check: "provisioned.step.versionCheck",
};

const STATE_KEYS: Record<string, MessageId> = {
  stopped: "provisioned.state.stopped",
  starting: "provisioned.state.starting",
  running: "provisioned.state.running",
  failed: "provisioned.state.failed",
  version_mismatch: "provisioned.state.versionMismatch",
  stopping: "provisioned.state.stopping",
};

function stateKey(state: string): MessageId {
  return STATE_KEYS[state] ?? "provisioned.state.stopped";
}

function ProvisionedRow({ row, owner, kindOffered }: { row: ProvisionedSummary; owner: boolean; kindOffered: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useRequest();
  const [pending, setPending] = useState<Pending | null>(null);
  const [leftovers, setLeftovers] = useState<string[]>([]);
  const starting = row.state === "starting";
  const failed = row.state === "failed" && row.failure;
  const stepLabel = (id: string) => t(STEP_KEYS[id] ?? "provisioned.step.createSecrets");
  const stop = (confirmed?: string[]) =>
    run(
      () => orchestrator.stopProvisionedDaemon(row.id, confirmed),
      (result) => (result.outcome === "confirmation_required" ? setPending({ kind: "stop", row, sessions: result.sessions }) : setPending(null)),
    );
  const remove = (confirmed: boolean) =>
    run(
      () => orchestrator.removeProvisionedDaemon(row.id, confirmed),
      (result) => {
        if (result.outcome === "confirmation_required") return setPending({ kind: "remove", row, items: result.willDelete });
        setPending(null);
        setLeftovers(result.leftovers);
      },
    );
  return (
    <View testID={`provisioned-row-${row.id}`} style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        <Text variant="bodyLarge" style={{ flexShrink: 1 }}>
          {row.name}
        </Text>
        <Text variant="labelMedium" testID={`provisioned-state-${row.id}`}>
          {t(stateKey(row.state))}
        </Text>
        {owner ? (
          <>
            {row.state === "stopped" || row.state === "failed" ? (
              <Button compact disabled={busy || !kindOffered} onPress={() => run(() => orchestrator.startProvisionedDaemon(row.id), () => undefined)} accessibilityLabel={t("provisioned.startNamed", { name: row.name })}>
                {t("provisioned.start")}
              </Button>
            ) : null}
            {row.state === "version_mismatch" ? (
              <Button compact disabled={busy} onPress={() => run(() => orchestrator.replaceProvisionedDaemon(row.id), () => undefined)} accessibilityLabel={t("provisioned.replaceNamed", { name: row.name })}>
                {t("provisioned.replace")}
              </Button>
            ) : null}
            {row.state === "running" || starting || row.state === "version_mismatch" ? (
              <Button compact disabled={busy} onPress={() => (clear(), stop())} accessibilityLabel={t("provisioned.stopNamed", { name: row.name })}>
                {t("provisioned.stop")}
              </Button>
            ) : null}
            <OverflowMenu label={t("provisioned.more", { name: row.name })} items={[{ id: "remove", label: t("provisioned.remove"), icon: "delete-outline", destructive: true, onPress: () => (clear(), remove(false)) }]} />
          </>
        ) : null}
      </View>
      {starting || failed ? (
        <StepProgress steps={STEPS.map((id) => ({ id, label: stepLabel(id) }))} {...(failed ? { failed: row.failure!.step } : row.step ? { current: row.step } : {})} />
      ) : null}
      {failed ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`provisioned-failure-${row.id}`}>
          {t("provisioned.failure", { step: stepLabel(row.failure!.step), cause: row.failure!.cause, reason: row.failure!.reason })}
        </Text>
      ) : null}
      {row.state === "version_mismatch" ? (
        <Text variant="bodySmall">{t("provisioned.mismatch", { version: row.daemon_version ?? "?", supported: (row.supported_versions ?? []).join(", ") })}</Text>
      ) : null}
      {leftovers.length > 0 ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("provisioned.leftovers", { name: row.name, items: leftovers.join(", ") })}
        </Text>
      ) : null}
      {failure && !pending ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
      {pending?.kind === "stop" ? (
        <ConfirmDialog
          testID="provisioned-stop-confirm"
          title={t("provisioned.stopTitle", { name: row.name })}
          body={t("provisioned.stopBody", { name: row.name, sessions: pending.sessions.join(", ") })}
          confirmLabel={t("provisioned.stopConfirm")}
          cancelLabel={t("common.cancel")}
          busy={busy}
          failure={failure ? t(failure) : null}
          onConfirm={() => stop(pending.sessions)}
          onDismiss={() => setPending(null)}
        />
      ) : null}
      {pending?.kind === "remove" ? (
        <ConfirmDialog
          testID="provisioned-remove-confirm"
          title={t("provisioned.removeTitle", { name: row.name })}
          body={t("provisioned.removeBody", { name: row.name, items: pending.items.join(", ") })}
          confirmLabel={t("provisioned.removeConfirm")}
          cancelLabel={t("common.cancel")}
          busy={busy}
          failure={failure ? t(failure) : null}
          onConfirm={() => remove(true)}
          onDismiss={() => setPending(null)}
        />
      ) : null}
    </View>
  );
}
