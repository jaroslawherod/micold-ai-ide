// Shows the connection state (FR-009, FR-014): "connecting" on the first open, the attempt count
// while reconnecting, and, once the retries are spent, the unreachable state with a Retry action.
// Nothing while connected. Announced politely to assistive technology.
import React, { useSyncExternalStore } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { assertNever, type ConnectionState } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import { AppBanner } from "../../../ui/AppBanner";

export function ConnectionBanner() {
  const t = useT();
  const { colors } = useTheme();
  const orchestrator = useApi().orchestrator;
  const { connection } = orchestrator;
  const state: ConnectionState = useSyncExternalStore(connection.subscribe, connection.get, connection.get);
  let text: string;
  let detail: string | null = null;
  switch (state.kind) {
    case "connected":
      return null;
    case "connecting":
      text = t("connection.connecting");
      break;
    case "reconnecting":
      // A rollout (#1742, FR-007): the orchestrator said `going_away`, the redial is under a second,
      // and nothing is shown unless it fails (the next attempt is a plain reconnect).
      if (state.rollout) return null;
      // A 4429 close (#1742): the orchestrator limits upgrades per address; the client words it itself.
      text = state.rateLimited ? t("error.rateLimited") : t("connection.reconnecting", { attempt: state.attempt });
      break;
    case "offline":
      text = t("connection.unreachable.title");
      detail = t("connection.unreachable.body");
      break;
    default:
      return assertNever(state);
  }
  return (
    // The page colour behind the banner's rounded corners, which sit flush at the top of the screen.
    <View style={{ backgroundColor: colors.background }}>
      <AppBanner
        testID="connection-banner"
        tone="error"
        text={detail ? `${text}. ${detail}` : text}
        action={state.kind === "offline" ? { label: t("connection.retry"), onPress: () => orchestrator.retry() } : undefined}
      />
    </View>
  );
}
