// Enrollment tokens in the Daemons section (#1729 US5, FR-019..FR-022). An Owner creates a one-time
// token (its dialog shows the secret, the command and the configuration once; closing it drops the
// secret from the page), lists pending and used tokens without any secret, and revokes a pending
// one. Anyone else gets `forbidden` for the list, and then nothing of this renders. `dialogSlot` is
// where #2142's pairing link goes: it is rendered in the create dialog with the created token.
import React, { useCallback, useEffect, useState, type ReactNode } from "react";
import { View } from "react-native";
import { ApiError, type EnrollmentToken, type EnrollmentTokenCreated } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { AppBanner } from "../../ui/AppBanner";
import { AppButton } from "../../ui/AppButton";
import { AppDialog, AppDialogScroll } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
import { CopyField } from "./CopyField";
import { IntlProvider, useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useRequest } from "../../platform/api/useRequest";

export type Enrollment =
  | { status: "loading" }
  /** The signed-in user is not the Owner: no token control is shown. */
  | { status: "forbidden" }
  | { status: "failed"; reason: MessageId }
  | { status: "ready"; tokens: EnrollmentToken[]; reload(): void };

/** Reads the token list, and again when `reload` is called or `refresh` changes (a daemon enrolled or went away); `forbidden` marks a non-Owner. */
export function useEnrollment(refresh = ""): Enrollment {
  const { orchestrator } = useApi();
  const [state, setState] = useState<Enrollment>({ status: "loading" });
  const [round, setRound] = useState(0);
  const reload = useCallback(() => setRound((n) => n + 1), []);
  useEffect(() => {
    let current = true;
    orchestrator.listEnrollmentTokens().then(
      (tokens) => current && setState({ status: "ready", tokens, reload }),
      (err: unknown) => {
        if (!current) return;
        if (err instanceof ApiError && err.code === "forbidden") setState({ status: "forbidden" });
        else setState({ status: "failed", reason: errorKeyOf(err) });
      },
    );
    return () => {
      current = false;
    };
  }, [orchestrator, reload, round, refresh]);
  return state;
}

const STATE_LABEL = {
  pending: "settings.enroll.state.pending",
  redeemed: "settings.enroll.state.redeemed",
  revoked: "settings.enroll.state.revoked",
  expired: "settings.enroll.state.expired",
} as const satisfies Record<EnrollmentToken["state"], MessageId>;


export function EnrollmentTokens({ enrollment, dialogSlot }: { enrollment: Enrollment; dialogSlot?: (created: EnrollmentTokenCreated) => ReactNode }) {
  const t = useT();
  const { formatDateTime } = useTranslator();
  const when = (seconds: number) => formatDateTime(new Date(seconds * 1000));
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const [created, setCreated] = useState<EnrollmentTokenCreated | null>(null);
  if (enrollment.status === "forbidden" || enrollment.status === "loading") return null;
  if (enrollment.status === "failed") {
    return <AppBanner testID="enroll-load-failed" tone="error" text={t("settings.enroll.loadFailed", { reason: t(enrollment.reason) })} />;
  }
  const { tokens, reload } = enrollment;
  const create = () =>
    run(
      () => orchestrator.createEnrollmentToken(),
      (token) => {
        setCreated(token);
        reload();
      },
    );
  const revoke = (token: EnrollmentToken) => run(() => orchestrator.revokeEnrollmentToken(token.tokenId), reload);
  return (
    <View testID="settings-enrollment" style={{ gap: spacing.sm }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        <AppText role="bodyStrong" accessibilityRole="header">
          {t("settings.enroll.title")}
        </AppText>
        <AppButton emphasis="tonal" disabled={busy} onPress={create} label={t("settings.enroll.create")} />
      </View>
      <AppText role="caption" tone="muted">
        {t("settings.enroll.hint")}
      </AppText>
      {failure ? <AppBanner testID="enroll-failure" tone="error" text={t(failure)} /> : null}
      {tokens.length === 0 ? <AppText tone="muted">{t("settings.enroll.none")}</AppText> : null}
      {tokens.map((token) => (
        <View key={token.tokenId} testID={`enroll-token-${token.tokenId}`} style={{ gap: spacing.xs }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
            <View style={{ flex: 1 }}>
              <AppText>
                {token.label ? `${token.label} · ` : ""}
                {t(STATE_LABEL[token.state])}
              </AppText>
            </View>
            {token.state === "pending" ? (
              <AppButton disabled={busy} onPress={() => revoke(token)} label={t("common.revoke")} accessibilityLabel={t("settings.enroll.revoke", { id: token.tokenId })} />
            ) : null}
          </View>
          <AppText role="caption" tone="muted">
            {t("settings.enroll.times", { created: when(token.createdAt), expires: when(token.expiresAt) })}
            {token.createdBy ? ` · ${t("settings.enroll.by", { user: token.createdBy })}` : ""}
            {token.usedByDaemon ? ` · ${t("settings.enroll.usedBy", { daemon: token.usedByDaemon })}` : ""}
          </AppText>
        </View>
      ))}
      <CreatedDialog created={created} onClose={() => setCreated(null)} slot={dialogSlot} />
    </View>
  );
}

// The dialog renders in a portal outside the section's providers, so it brings its own translator.
function CreatedDialog({ created, onClose, slot }: { created: EnrollmentTokenCreated | null; onClose(): void; slot: ((created: EnrollmentTokenCreated) => ReactNode) | undefined }) {
  // The title and the button are drawn by the dialog, so they are translated here.
  const t = useT();
  return (
    <AppDialog
      visible={created !== null}
      onDismiss={onClose}
      testID="enroll-token-dialog"
      title={t("settings.enroll.dialogTitle")}
      actions={<AppButton onPress={onClose} label={t("common.close")} />}
    >
      {created ? (
        <AppDialogScroll testID="enroll-token-body">
          <IntlProvider>
            <CreatedBody created={created} slot={slot} />
          </IntlProvider>
        </AppDialogScroll>
      ) : null}
    </AppDialog>
  );
}

function CreatedBody({ created, slot }: { created: EnrollmentTokenCreated; slot: ((created: EnrollmentTokenCreated) => ReactNode) | undefined }) {
  const t = useT();
  const { formatDateTime } = useTranslator();
  const when = (seconds: number) => formatDateTime(new Date(seconds * 1000));
  return (
    <View style={{ gap: spacing.sm }}>
      <AppText role="caption" accessibilityRole="alert">
        {t("settings.enroll.once", { expires: when(created.expiresAt) })}
      </AppText>
      <CopyField testID="enroll-token-secret" label={t("settings.enroll.tokenLabel")} value={created.token} />
      <CopyField testID="enroll-token-command" label={t("settings.enroll.commandLabel")} value={created.command} />
      <CopyField testID="enroll-token-config" label={t("settings.enroll.configLabel")} value={created.configLine} />
      <AppText role="caption" tone="muted">
        {t("settings.enroll.commandHint")}
      </AppText>
      {slot ? slot(created) : null}
    </View>
  );
}
