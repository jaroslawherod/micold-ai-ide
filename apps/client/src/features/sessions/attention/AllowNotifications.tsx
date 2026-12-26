// The offer to allow browser notifications, while the browser has not been asked (#2061 T058).
import React, { useState } from "react";
import { View } from "react-native";
import { useT } from "../../../i18n/IntlProvider";
import { notifyPermission, requestNotifyPermission, type NotifyPermission } from "../../../platform/notify";
import { AppButton } from "../../../ui";

export function AllowNotifications({ compact }: { compact?: boolean }) {
  const t = useT();
  const [permission, setPermission] = useState<NotifyPermission>(notifyPermission);
  if (permission !== "default") return null;
  return (
    <View style={{ alignItems: "flex-start" }}>
      <AppButton compact={compact} testID="attention-allow" label={t("attention.allow")} onPress={() => void requestNotifyPermission().then(setPermission)} />
    </View>
  );
}
