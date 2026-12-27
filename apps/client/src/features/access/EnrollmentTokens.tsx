// Enrollment tokens in the Daemons section (#1729 US5, FR-019..FR-022). An Owner creates a one-time
// token (its dialog shows the secret, the command and the configuration once; closing it drops the
// secret from the page), lists pending and used tokens without any secret, and revokes a pending
// one. Anyone else gets `forbidden` for the list, and then nothing of this renders. `dialogSlot` is
// where #2142's pairing link goes: it is rendered in the create dialog with the created token.
import React, { useCallback, useEffect, useState, type ReactNode } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import { ApiError, type EnrollmentToken, type EnrollmentTokenCreated } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { AppDialog } from "../../ui/AppDialog";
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
    return (
      <Text accessibilityRole="alert" variant="bodySmall">
        {t("settings.enroll.loadFailed", { reason: t(enrollment.reason) })}
      </Text>
    );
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
    <View testID="settings-enrollment" style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        <Text variant="titleSmall" accessibilityRole="header">
          {t("settings.enroll.title")}
        </Text>
        <Button compact mode="outlined" disabled={busy} onPress={create} accessibilityLabel={t("settings.enroll.create")}>
          {t("settings.enroll.create")}
        </Button>
      </View>
      <Text variant="bodySmall">{t("settings.enroll.hint")}</Text>
      {tokens.length === 0 ? <Text variant="bodyMedium">{t("settings.enroll.none")}</Text> : null}
      {tokens.map((token) => (
        <View key={token.tokenId} testID={`enroll-token-${token.tokenId}`} style={{ gap: 2 }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
            <Text variant="bodyMedium" style={{ flex: 1 }}>
              {token.label ? `${token.label} · ` : ""}
              {t(STATE_LABEL[token.state])}
            </Text>
            {token.state === "pending" ? (
              <Button compact disabled={busy} onPress={() => revoke(token)} accessibilityLabel={t("settings.enroll.revoke", { id: token.tokenId })}>
                {t("common.revoke")}
              </Button>
            ) : null}
          </View>
          <Text variant="labelSmall">
            {t("settings.enroll.times", { created: when(token.createdAt), expires: when(token.expiresAt) })}
            {token.createdBy ? ` · ${t("settings.enroll.by", { user: token.createdBy })}` : ""}
            {token.usedByDaemon ? ` · ${t("settings.enroll.usedBy", { daemon: token.usedByDaemon })}` : ""}
          </Text>
        </View>
      ))}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
      <CreatedDialog created={created} onClose={() => setCreated(null)} slot={dialogSlot} />
    </View>
  );
}

// The dialog renders in a portal outside the section's providers, so it brings its own translator.
function CreatedDialog({ created, onClose, slot }: { created: EnrollmentTokenCreated | null; onClose(): void; slot: ((created: EnrollmentTokenCreated) => ReactNode) | undefined }) {
  return (
    <AppDialog visible={created !== null} onDismiss={onClose} testID="enroll-token-dialog">
      {created ? (
        <IntlProvider>
          <CreatedBody created={created} onClose={onClose} slot={slot} />
        </IntlProvider>
      ) : null}
    </AppDialog>
  );
}

function CreatedBody({ created, onClose, slot }: { created: EnrollmentTokenCreated; onClose(): void; slot: ((created: EnrollmentTokenCreated) => ReactNode) | undefined }) {
  const t = useT();
  const { formatDateTime } = useTranslator();
  const when = (seconds: number) => formatDateTime(new Date(seconds * 1000));
  return (
    <View style={{ gap: spacing.sm, padding: spacing.md }}>
      <Text variant="titleMedium" accessibilityRole="header">
        {t("settings.enroll.dialogTitle")}
      </Text>
      <Text variant="bodySmall" accessibilityRole="alert">
        {t("settings.enroll.once", { expires: when(created.expiresAt) })}
      </Text>
      <CopyField testID="enroll-token-secret" label={t("settings.enroll.tokenLabel")} value={created.token} />
      <CopyField testID="enroll-token-command" label={t("settings.enroll.commandLabel")} value={created.command} />
      <CopyField testID="enroll-token-config" label={t("settings.enroll.configLabel")} value={created.configLine} />
      <Text variant="bodySmall">{t("settings.enroll.commandHint")}</Text>
      {slot ? slot(created) : null}
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button onPress={onClose} accessibilityLabel={t("common.close")}>
          {t("common.close")}
        </Button>
      </View>
    </View>
  );
}
