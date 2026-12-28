// The Users section (#1953 US1, FR-001, FR-005): an owner sees every active user with role and
// linked identities, changes a role and removes a user after a confirmation that names them. The
// last-owner refusal shows in words; an `unknown_user` refusal means the row is gone, so the list is
// read again. Below 600 px each row is a card. Anyone else gets a not-allowed state: by their role with no
// request (#3109 FR-002), and by the orchestrator's `forbidden`.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import type { UserRole, UserSummary } from "@micold/protocol";
import { AppButton, AppText } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { ChoiceGroup } from "../../ui/ChoiceGroup";
import { SettingsBlock, SettingsColumns } from "../../ui/SettingsCard";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { useLayout } from "../../theme/layout";
import { spacing } from "../../theme/tokens.generated";
import { useCallerRole } from "../../platform/api/useMayChange";
import { useRequest } from "../../platform/api/useRequest";
import { useUsers } from "./useUsers";

const ROLES: readonly UserRole[] = ["owner", "operator", "viewer"];
const ROLE_LABEL = {
  owner: "users.role.owner",
  operator: "users.role.operator",
  viewer: "users.role.viewer",
} as const satisfies Record<UserRole, MessageId>;

export function Users() {
  return useCallerRole() === "owner" ? <OwnerUsers /> : <NotAllowed />;
}

function NotAllowed() {
  return <AppText testID="settings-users-forbidden">{useT()("users.notAllowed")}</AppText>;
}

function OwnerUsers() {
  const users = useUsers();
  const t = useT();
  if (users.status === "forbidden") return <NotAllowed />;
  if (users.status === "unavailable") {
    return (
      <AppText testID="settings-users-unavailable">
        {t("users.unavailable")}
      </AppText>
    );
  }
  // A list that could not be read again stays, under the reason.
  return (
    <>
      {users.failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("users.loadFailed", { reason: t(users.failure) })}
        </AppText>
      ) : null}
      {users.users ? <UserList users={users.users} reload={users.reload} /> : null}
    </>
  );
}

function UserList({ users, reload }: { users: UserSummary[]; reload(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useRequest();
  const [removing, setRemoving] = useState<UserSummary | null>(null);
  // The user is already gone, or another owner changed the owners first: show the list as it is now.
  useEffect(() => {
    if (failure === "refusal.unknownUser" || failure === "refusal.lastOwner") reload();
  }, [failure, reload]);
  const setRole = (user: UserSummary, role: UserRole) => {
    if (role !== user.role) run(() => orchestrator.setUserRole(user.id, role), reload);
  };
  const confirmRemove = () => {
    if (removing) {
      run(
        () => orchestrator.removeUser(removing.id),
        () => {
          setRemoving(null);
          reload();
        },
      );
    }
  };
  return (
    <View testID="settings-users" style={{ gap: spacing.sm }}>
      {users.length === 0 ? <AppText>{t("users.none")}</AppText> : null}
      <SettingsColumns>
        {users.map((user) => (
          <UserRow key={user.id} user={user} busy={busy} onRole={(role) => setRole(user, role)} onRemove={() => { clear(); setRemoving(user); }} />
        ))}
      </SettingsColumns>
      {failure && !removing ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID="settings-users-failure">
          {t(failure)}
        </AppText>
      ) : null}
      {removing ? (
        <ConfirmDialog
          testID="users-remove-dialog"
          title={t("users.remove.title")}
          body={t("users.remove.body", { name: removing.name })}
          confirmLabel={t("common.remove")}
          destructive
          cancelLabel={t("common.cancel")}
          busy={busy}
          failure={failure ? t(failure) : null}
          onConfirm={confirmRemove}
          onDismiss={() => {
            clear();
            setRemoving(null);
          }}
        />
      ) : null}
    </View>
  );
}

/** The narrowest the name and date stand beside the role choices, in px: a narrower column wraps the row. */
const NAME_MIN = 200;

function UserRow({ user, busy, onRole, onRemove }: { user: UserSummary; busy: boolean; onRole(role: UserRole): void; onRemove(): void }) {
  const t = useT();
  const { formatDateTime } = useTranslator();
  const { wide } = useLayout();
  return (
    <SettingsBlock testID={`user-row-${user.id}`}>
    <View style={{ gap: spacing.xs }}>
      <View testID={`user-row-${user.id}-layout`} style={{ flexDirection: wide ? "row" : "column", alignItems: wide ? "center" : "stretch", gap: spacing.sm, flexWrap: "wrap" }}>
        <View style={{ flex: wide ? 1 : undefined, minWidth: wide ? NAME_MIN : 0 }}>
          <AppText role="bodyStrong">{user.name}</AppText>
          <AppText role="caption" tone="muted">{t("users.created", { when: formatDateTime(new Date(user.createdAt * 1000)) })}</AppText>
        </View>
        <ChoiceGroup
          testID={`user-role-${user.id}`}
          label={t("users.role.label", { name: user.name })}
          value={user.role}
          options={ROLES.map((value) => ({ value, label: t(ROLE_LABEL[value]) }))}
          onChange={(role) => !busy && onRole(role)}
        />
        <AppButton label={t("common.remove")} disabled={busy} onPress={onRemove} accessibilityLabel={t("users.remove.label", { name: user.name })} />
      </View>
      {user.identities.length === 0 ? <AppText role="caption" tone="muted">{t("users.identity.none")}</AppText> : null}
      {user.identities.map((identity, i) => (
        <AppText role="caption" tone="muted" key={`${identity.provider}-${i}`} testID={`user-identity-${user.id}-${i}`}>
          {identity.email ? t("users.identity.email", { provider: identity.provider, email: identity.email }) : identity.provider}
          {identity.email && !identity.verified ? ` · ${t("users.identity.unverified")}` : ""}
        </AppText>
      ))}
    </View>
    </SettingsBlock>
  );
}
