// The invites of the Users section (#1953 US2, FR-002, FR-006, FR-016): an owner creates an invite
// (role, an email or an unaddressed link, a lifetime; a week by default), sees the link once in a
// dialog with a copy control, and lists open, redeemed and expired invites without any token. The
// link lives only in the dialog's state: closing it drops it, and nothing here logs it. An expired
// or redeemed invite has no link to copy. Anyone else gets `forbidden` and nothing renders.
import React, { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import { ApiError, type InviteCreated, type InviteSummary, type UserRole } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { AppDialog } from "../../components/AppDialog";
import { ChoiceGroup } from "../../components/ChoiceGroup";
import { CopyField } from "../../components/CopyField";
import { IntlProvider, useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";
import { useRequest } from "../projects/useRequest";

type InvitesState =
  | { status: "hidden" }
  | { status: "failed"; reason: MessageId }
  | { status: "ready"; invites: InviteSummary[]; reload(): void };

function useInvites(): InvitesState {
  const { orchestrator } = useApi();
  const [state, setState] = useState<InvitesState>({ status: "hidden" });
  const [round, setRound] = useState(0);
  const reload = useCallback(() => setRound((n) => n + 1), []);
  useEffect(() => {
    let current = true;
    orchestrator.listInvites().then(
      (invites) => current && setState({ status: "ready", invites, reload }),
      (err: unknown) => {
        if (!current) return;
        // The Users section already says "not allowed" or "not offered": nothing more here.
        if (err instanceof ApiError && (err.code === "forbidden" || err.code === "unknown_type")) setState({ status: "hidden" });
        else setState({ status: "failed", reason: errorKeyOf(err) });
      },
    );
    return () => {
      current = false;
    };
  }, [orchestrator, reload, round]);
  return state;
}

const ROLES: readonly UserRole[] = ["owner", "operator", "viewer"];
const ROLE_LABEL = {
  owner: "users.role.owner",
  operator: "users.role.operator",
  viewer: "users.role.viewer",
} as const satisfies Record<UserRole, MessageId>;
const LIFETIMES = [
  { value: "day", seconds: 86_400, label: "invites.lifetime.day" },
  { value: "week", seconds: 604_800, label: "invites.lifetime.week" },
  { value: "month", seconds: 2_592_000, label: "invites.lifetime.month" },
] as const satisfies readonly { value: string; seconds: number; label: MessageId }[];
type Lifetime = (typeof LIFETIMES)[number]["value"];

/** The page an invited person opens: this page with `?invite=<token>` (docs/user-guide, Signing in). */
export function inviteLink(token: string): string {
  const origin = (globalThis as { location?: { origin?: string } }).location?.origin ?? "";
  return `${origin}/?invite=${encodeURIComponent(token)}`;
}

export function Invites() {
  const invites = useInvites();
  const t = useT();
  if (invites.status === "hidden") return null;
  if (invites.status === "failed") {
    return (
      <Text accessibilityRole="alert" variant="bodySmall">
        {t("invites.loadFailed", { reason: t(invites.reason) })}
      </Text>
    );
  }
  return <InviteSection invites={invites.invites} reload={invites.reload} />;
}

function InviteSection({ invites, reload }: { invites: InviteSummary[]; reload(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useRequest();
  const [role, setRole] = useState<UserRole>("viewer");
  const [addressed, setAddressed] = useState<"email" | "any">("email");
  const [email, setEmail] = useState("");
  const [lifetime, setLifetime] = useState<Lifetime>("week");
  const [created, setCreated] = useState<InviteCreated | null>(null);
  const create = () => {
    const ttlSeconds = LIFETIMES.find((l) => l.value === lifetime)!.seconds;
    const address = addressed === "email" ? email.trim() : "";
    run(
      () => orchestrator.createInvite({ role, ttlSeconds, ...(address ? { email: address } : {}) }),
      (invite) => {
        setCreated(invite);
        setEmail("");
        reload();
      },
    );
  };
  return (
    <View testID="settings-invites" style={{ gap: spacing.sm, marginTop: spacing.md }}>
      <Text variant="titleSmall" accessibilityRole="header">
        {t("invites.title")}
      </Text>
      <ChoiceGroup
        testID="invite-role"
        label={t("invites.form.role")}
        value={role}
        options={ROLES.map((value) => ({ value, label: t(ROLE_LABEL[value]) }))}
        onChange={(value) => !busy && setRole(value)}
      />
      <ChoiceGroup
        testID="invite-address"
        label={t("invites.form.address")}
        value={addressed}
        options={[
          { value: "email", label: t("invites.form.addressEmail") },
          { value: "any", label: t("invites.form.addressAny") },
        ]}
        onChange={(value) => !busy && setAddressed(value)}
      />
      {addressed === "email" ? (
        <TextInput
          dense
          label={t("invites.form.email")}
          accessibilityLabel={t("invites.form.email")}
          value={email}
          onChangeText={setEmail}
          autoCapitalize="none"
          keyboardType="email-address"
          disabled={busy}
          testID="invite-email"
        />
      ) : null}
      <ChoiceGroup
        testID="invite-lifetime"
        label={t("invites.form.lifetime")}
        value={lifetime}
        options={LIFETIMES.map((l) => ({ value: l.value, label: t(l.label) }))}
        onChange={(value) => !busy && setLifetime(value)}
      />
      <View style={{ flexDirection: "row" }}>
        <Button mode="outlined" compact disabled={busy || (addressed === "email" && email.trim() === "")} onPress={create} accessibilityLabel={t("invites.create")}>
          {t("invites.create")}
        </Button>
      </View>
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID="settings-invites-failure">
          {t(failure)}
        </Text>
      ) : null}
      {invites.length === 0 ? <Text variant="bodyMedium">{t("invites.none")}</Text> : null}
      {invites.map((invite) => (
        <InviteRowView key={invite.id} invite={invite} />
      ))}
      <CreatedDialog
        created={created}
        onClose={() => {
          clear();
          setCreated(null);
        }}
      />
    </View>
  );
}

function InviteRowView({ invite }: { invite: InviteSummary }) {
  const t = useT();
  const { formatDateTime } = useTranslator();
  const when = (seconds: number) => formatDateTime(new Date(seconds * 1000));
  const state: MessageId = invite.redeemed ? "invites.state.redeemed" : invite.expired ? "invites.state.expired" : "invites.state.open";
  return (
    <View testID={`invite-row-${invite.id}`} style={{ gap: 2 }}>
      <Text variant="bodyMedium">
        {t("invites.row", {
          role: t(ROLE_LABEL[invite.role]),
          address: invite.email ?? t("invites.address.any"),
          state: t(state),
        })}
      </Text>
      <Text variant="labelSmall">
        {t("invites.times", { created: when(invite.createdAt), user: invite.createdBy, expires: when(invite.expiresAt) })}
      </Text>
    </View>
  );
}

// The dialog renders in a portal outside the section's providers, so it brings its own translator.
function CreatedDialog({ created, onClose }: { created: InviteCreated | null; onClose(): void }) {
  return (
    <AppDialog visible={created !== null} onDismiss={onClose} testID="invite-created-dialog">
      {created ? (
        <IntlProvider>
          <CreatedBody created={created} onClose={onClose} />
        </IntlProvider>
      ) : null}
    </AppDialog>
  );
}

function CreatedBody({ created, onClose }: { created: InviteCreated; onClose(): void }) {
  const t = useT();
  const { formatDateTime } = useTranslator();
  return (
    <View style={{ gap: spacing.sm, padding: spacing.md }}>
      <Text variant="titleMedium" accessibilityRole="header">
        {t("invites.dialog.title")}
      </Text>
      <Text variant="bodySmall" accessibilityRole="alert">
        {t("invites.dialog.once", { expires: formatDateTime(new Date(created.expiresAt * 1000)) })}
      </Text>
      <CopyField testID="invite-link" label={t("invites.dialog.link")} value={inviteLink(created.token)} />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button onPress={onClose} accessibilityLabel={t("common.close")}>
          {t("common.close")}
        </Button>
      </View>
    </View>
  );
}
