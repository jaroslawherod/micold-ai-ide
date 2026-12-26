// The Users section (#1953 US1, FR-001, FR-005): an owner sees every active user with role and
// linked identities, changes a role and removes a user after a confirmation that names them. The
// last-owner refusal shows in words; an `unknown_user` refusal means the row is gone, so the list is
// read again. Below 600 px each row is a card. Anyone else gets `forbidden` and a not-allowed state.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Surface, Text } from "react-native-paper";
import type { UserRole, UserSummary } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { ChoiceGroup } from "../../ui/ChoiceGroup";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { useLayout } from "../../theme/layout";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { useUsers } from "./useUsers";

const ROLES: readonly UserRole[] = ["owner", "operator", "viewer"];
const ROLE_LABEL = {
  owner: "users.role.owner",
  operator: "users.role.operator",
  viewer: "users.role.viewer",
} as const satisfies Record<UserRole, MessageId>;

export function Users() {
  const users = useUsers();
  const t = useT();
  if (users.status === "loading") return null;
  if (users.status === "forbidden") {
    return (
      <Text variant="bodyMedium" testID="settings-users-forbidden">
        {t("users.notAllowed")}
      </Text>
    );
  }
  if (users.status === "unavailable") {
    return (
      <Text variant="bodyMedium" testID="settings-users-unavailable">
        {t("users.unavailable")}
      </Text>
    );
  }
  if (users.status === "failed") {
    return (
      <Text accessibilityRole="alert" variant="bodySmall">
        {t("users.loadFailed", { reason: t(users.reason) })}
      </Text>
    );
  }
  return <UserList users={users.users} reload={users.reload} />;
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
      {users.length === 0 ? <Text variant="bodyMedium">{t("users.none")}</Text> : null}
      {users.map((user) => (
        <UserRow key={user.id} user={user} busy={busy} onRole={(role) => setRole(user, role)} onRemove={() => { clear(); setRemoving(user); }} />
      ))}
      {failure && !removing ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID="settings-users-failure">
          {t(failure)}
        </Text>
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

function UserRow({ user, busy, onRole, onRemove }: { user: UserSummary; busy: boolean; onRole(role: UserRole): void; onRemove(): void }) {
  const t = useT();
  const { formatDateTime } = useTranslator();
  const { wide } = useLayout();
  return (
    <Surface testID={`user-row-${user.id}`} elevation={wide ? 0 : 1} style={{ padding: spacing.md, gap: spacing.xs, borderRadius: 12 }}>
      <View testID={`user-row-${user.id}-layout`} style={{ flexDirection: wide ? "row" : "column", alignItems: wide ? "center" : "stretch", gap: spacing.sm, flexWrap: "wrap" }}>
        <View style={{ flex: wide ? 1 : undefined, gap: 2 }}>
          <Text variant="titleSmall">{user.name}</Text>
          <Text variant="labelSmall">{t("users.created", { when: formatDateTime(new Date(user.createdAt * 1000)) })}</Text>
        </View>
        <ChoiceGroup
          testID={`user-role-${user.id}`}
          label={t("users.role.label", { name: user.name })}
          value={user.role}
          options={ROLES.map((value) => ({ value, label: t(ROLE_LABEL[value]) }))}
          onChange={(role) => !busy && onRole(role)}
        />
        <Button compact disabled={busy} onPress={onRemove} accessibilityLabel={t("users.remove.label", { name: user.name })}>
          {t("common.remove")}
        </Button>
      </View>
      {user.identities.length === 0 ? <Text variant="bodySmall">{t("users.identity.none")}</Text> : null}
      {user.identities.map((identity, i) => (
        <Text key={`${identity.provider}-${i}`} variant="bodySmall" testID={`user-identity-${user.id}-${i}`}>
          {identity.email ? t("users.identity.email", { provider: identity.provider, email: identity.email }) : identity.provider}
          {identity.email && !identity.verified ? ` · ${t("users.identity.unverified")}` : ""}
        </Text>
      ))}
    </Surface>
  );
}
