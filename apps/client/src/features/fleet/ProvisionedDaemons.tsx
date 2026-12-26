// Provisioned daemons in Settings > Daemons (#1957 US1): the orchestrator creates, starts and stops
// them. The rows and a start's progress come from the snapshot (FR-008), so a reload or a second
// browser shows the same; an owner adds, starts, stops, replaces and removes, anyone else only reads.
// A standing daemon is not here: it keeps forget and revoke in DaemonConnections (US3).
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { ApiError, type ProvisionedSummary, type ProvisionerKind, type UnsavedWork } from "@micold/protocol";
import { AppButton, AppPill, AppText, type PillTone } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useCallerRole, useChangingState } from "../../platform/api/useMayChange";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { IconAction } from "../../ui/IconAction";
import { OverflowMenu } from "../../ui/OverflowMenu";
import { SettingsCard } from "../../ui/SettingsCard";
import { UnsavedWorkList } from "../../ui/UnsavedWorkList";
import { StepProgress } from "./StepProgress";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import en from "../../i18n/en.json";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { useRequest } from "../../platform/api/useRequest";
import { AddDaemonDialog } from "./AddDaemonDialog";

const STEPS = ["create_secrets", "create_volume", "create_pod", "await_pod", "await_link", "version_check"] as const;

type Pending = { kind: "stop"; row: ProvisionedSummary; sessions: string[] } | { kind: "remove"; row: ProvisionedSummary; items: string[]; unsaved?: UnsavedWork };

export function ProvisionedDaemons() {
  const t = useT();
  const { orchestrator } = useApi();
  const owner = useCallerRole() === "owner";
  const rows = useSnapshot((s) => s.snapshot?.provisioned) ?? [];
  const [kinds, setKinds] = useState<ProvisionerKind[] | null>(null);
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<ProvisionedSummary | null>(null);
  // What a removal could not clean up outlives the row it came from (FR-021).
  const [leftovers, setLeftovers] = useState<{ name: string; items: string[] } | null>(null);
  useEffect(() => {
    let current = true;
    orchestrator.listProvisioners().then(
      (k) => current && (setKinds(k), setLoadFailure(null)),
      // An orchestrator that predates provisioning offers no kind; that is not a failure.
      (err: unknown) => {
        if (!current) return;
        if (err instanceof ApiError && err.code === "unknown_type") setKinds([]);
        else setLoadFailure(errorKeyOf(err));
      },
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
        <AppText testID="provisioned-unavailable">
          {reason ? t("provisioned.unavailable", { reason }) : t("provisioned.unavailableNoReason")}
        </AppText>
      </SettingsCard>
    );
  }
  return (
    <SettingsCard testID="provisioned-daemons" title={t("provisioned.title")}>
      {loadFailure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("provisioned.loadFailed", { reason: t(loadFailure) })}
        </AppText>
      ) : null}
      {kinds !== null && offered.length === 0 ? (
        <AppText role="caption" tone="muted" testID="provisioned-unavailable">
          {reason ? t("provisioned.unavailable", { reason }) : t("provisioned.unavailableNoReason")}
        </AppText>
      ) : null}
      {rows.length === 0 ? <AppText>{t("provisioned.none")}</AppText> : null}
      {rows.map((row) => (
        <ProvisionedRow key={row.id} row={row} owner={owner} kindOffered={offered.some((k) => k.kind === row.kind)} onEdit={() => setEditing(row)} onRemoved={(items) => setLeftovers(items.length > 0 ? { name: row.name, items } : null)} />
      ))}
      {leftovers ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID="provisioned-leftovers">
          {t("provisioned.leftovers", { name: leftovers.name, items: leftovers.items.join(", ") })}
        </AppText>
      ) : null}
      {owner && offered.length > 0 ? (
        <View style={{ flexDirection: "row" }}>
          <AppButton label={t("provisioned.add")} emphasis="tonal" onPress={() => setAdding(true)} />
        </View>
      ) : null}
      {adding ? <AddDaemonDialog kinds={offered} onClose={() => setAdding(false)} /> : null}
      {editing && owner ? <AddDaemonDialog kinds={offered} edit={{ id: editing.id, name: editing.name, kind: editing.kind }} onClose={() => setEditing(null)} /> : null}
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

const STATE_TONE: Record<string, PillTone> = { running: "success", failed: "error", version_mismatch: "warning" };

function stateKey(state: string): MessageId | undefined {
  return STATE_KEYS[state];
}

/** The catalog key of a coordinator's cause, when the catalog has it: the server's `coordinator.pod.not_enrolled` is `coordinator.pod.notEnrolled`. */
function causeKey(cause: string): MessageId | undefined {
  const key = cause.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return key in en ? (key as MessageId) : undefined;
}

/** The catalog key of a coordinator's runtime state. */
function coordinatorStateKey(state: string): MessageId | undefined {
  const key = `coordinator.state.${state}`;
  return key in en ? (key as MessageId) : undefined;
}

function ProvisionedRow({ row, owner, kindOffered, onEdit, onRemoved }: { row: ProvisionedSummary; owner: boolean; kindOffered: boolean; onEdit(): void; onRemoved(leftovers: string[]): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useRequest();
  // Reads as closed while the caller is not an owner, and stays closed after a later raise.
  const [pending, setPending] = useChangingState<Pending | null>(null);
  const starting = row.state === "starting";
  const failed = row.state === "failed" && row.failure;
  // A coordinator's dedicated daemon is the coordinator's, not the owner's (#2460, FR-015).
  const coordinator = row.coordinator;
  // A worker's too; one that belongs to no worker any more can be removed here, and any other is refused in words (#2915 FR-021, FR-028).
  const worker = row.role === "worker";
  const actions = owner && !coordinator && !worker;
  const moreActions = <OverflowMenu label={t("provisioned.more", { name: row.name })} items={[{ id: "remove", label: t("provisioned.remove"), icon: "delete-outline", destructive: true, onPress: () => (clear(), remove(false)) }]} />;
  const stepLabel = (id: string) => t(STEP_KEYS[id] ?? "provisioned.step.createSecrets");
  const stop = (confirmed?: string[]) =>
    run(
      () => orchestrator.stopProvisionedDaemon(row.id, confirmed),
      (result) => (result.outcome === "confirmation_required" ? setPending({ kind: "stop", row, sessions: result.sessions }) : setPending(null)),
    );
  const remove = (confirmed: boolean) =>
    run(
      // The row leaves the snapshot before this answer lands and unmounts with it, so the leftovers are reported here, not in the row's own callback.
      () =>
        orchestrator.removeProvisionedDaemon(row.id, confirmed).then((result) => {
          if (result.outcome === "removed") onRemoved(result.leftovers);
          return result;
        }),
      (result) => (result.outcome === "confirmation_required" ? setPending({ kind: "remove", row, items: result.willDelete, ...(result.unsaved ? { unsaved: result.unsaved } : {}) }) : setPending(null)),
    );
  return (
    <View testID={`provisioned-row-${row.id}`} style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        <AppText role="bodyStrong">
          {row.name}
        </AppText>
        <AppPill label={stateKey(row.state) ? t(stateKey(row.state)!) : row.state} tone={STATE_TONE[row.state] ?? "neutral"} textTestID={`provisioned-state-${row.id}`} />
        {actions ? (
          <>
            {row.state === "stopped" || row.state === "failed" ? (
              <AppButton label={t("provisioned.start")} disabled={busy || !kindOffered} onPress={() => run(() => orchestrator.startProvisionedDaemon(row.id), () => undefined)} accessibilityLabel={t("provisioned.startNamed", { name: row.name })} />
            ) : null}
            {row.state === "version_mismatch" ? (
              <AppButton label={t("provisioned.replace")} disabled={busy} onPress={() => run(() => orchestrator.replaceProvisionedDaemon(row.id), () => undefined)} accessibilityLabel={t("provisioned.replaceNamed", { name: row.name })} />
            ) : null}
            {row.state === "running" || starting || row.state === "version_mismatch" ? (
              <AppButton label={t("provisioned.stop")} disabled={busy} onPress={() => (clear(), stop())} accessibilityLabel={t("provisioned.stopNamed", { name: row.name })} />
            ) : null}
            {row.state === "stopped" || row.state === "failed" ? (
              <IconAction icon="pencil-outline" label={t("provisioned.editNamed", { name: row.name })} disabled={busy} onPress={onEdit} testID={`provisioned-edit-${row.id}`} />
            ) : null}
            {moreActions}
          </>
        ) : null}
        {owner && worker ? moreActions : null}
      </View>
      {worker && coordinator ? (
        <AppText role="caption" tone="muted" testID={`provisioned-coordinator-${row.id}`}>
          {t("coordinator.pod.workerOf", { name: coordinator.name })}
        </AppText>
      ) : coordinator ? (
        <AppText role="caption" tone="muted" testID={`provisioned-coordinator-${row.id}`}>
          {t("coordinator.pod.ownedBy", { name: coordinator.name, state: coordinatorStateKey(coordinator.state) ? t(coordinatorStateKey(coordinator.state)!) : coordinator.state })}
          {coordinator.cause ? ` ${causeKey(coordinator.cause) ? t(causeKey(coordinator.cause)!) : coordinator.cause}` : ""}
          {owner ? ` ${t("coordinator.pod.owned")}` : ""}
        </AppText>
      ) : null}
      {starting || failed ? (
        <StepProgress steps={STEPS.map((id) => ({ id, label: stepLabel(id) }))} {...(failed ? { failed: row.failure!.step } : row.step ? { current: row.step } : {})} />
      ) : null}
      {failed ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID={`provisioned-failure-${row.id}`}>
          {t("provisioned.failure", { step: stepLabel(row.failure!.step), cause: row.failure!.cause, reason: row.failure!.reason })}
        </AppText>
      ) : null}
      {row.state === "version_mismatch" ? (
        <AppText role="caption" tone="muted">{t("provisioned.mismatch", { version: row.daemon_version ?? "?", supported: (row.supported_versions ?? []).join(", ") })}</AppText>
      ) : null}
      {failure && !pending ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
      {pending?.kind === "stop" ? (
        <ConfirmDialog
          testID="provisioned-stop-confirm"
          title={t("provisioned.stopTitle", { name: row.name })}
          body={t("provisioned.stopBody", { name: row.name, sessions: pending.sessions.join(", ") })}
          confirmLabel={t("provisioned.stopConfirm")}
          destructive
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
          destructive
          cancelLabel={t("common.cancel")}
          busy={busy}
          failure={failure ? t(failure) : null}
          onConfirm={() => remove(true)}
          onDismiss={() => setPending(null)}
        >
          {pending.unsaved ? <UnsavedWorkList work={pending.unsaved} testID="provisioned-remove-unsaved" /> : null}
        </ConfirmDialog>
      ) : null}
    </View>
  );
}
