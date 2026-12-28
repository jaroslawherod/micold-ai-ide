// The message in the place of what needs a daemon while none is online (#3074 FR-015, contracts/ui.md). It has
// no action: nothing a user could do about it is in the client. `t` and the state come from the caller: a
// dialog's content has no provider above it but the theme's.
import React from "react";
import { ActivityIndicator, useTheme } from "react-native-paper";
import type { Translator } from "../../i18n/translator";
import { useReducedMotion } from "../../platform/reducedMotion";
import { AppBanner, EmptyState } from "../../ui";
import { AppIcon } from "../../ui/AppIcon";
import { NO_DAEMON_TITLE, type NoDaemon } from "./noDaemon";

/** The progress mark and its still stand-in take the same room, in px. */
const MARK_SIZE = 24;

export function NoDaemonNotice({ t, state }: { t: Translator["t"]; state: NoDaemon }) {
  const still = useReducedMotion();
  const { colors } = useTheme();
  const title = t(NO_DAEMON_TITLE[state.state]);
  if (state.state === "failed") {
    // The recorded cause may end its own sentence.
    return <AppBanner tone="error" testID="no-daemon-failed" text={t("noDaemon.failed.text", { reason: state.cause.replace(/[.\s]+$/, "") })} />;
  }
  if (state.state === "none") return <EmptyState testID="no-daemon-none" icon="lan-disconnect" title={title} text={t("noDaemon.none.text")} />;
  return (
    <EmptyState testID="no-daemon-waiting" title={title} text={t("noDaemon.waiting.text")}>
      {still ? <AppIcon testID="no-daemon-still" name="timer-sand" size={MARK_SIZE} color={colors.onSurfaceVariant} /> : <ActivityIndicator testID="no-daemon-progress" size={MARK_SIZE} accessibilityLabel={title} />}
    </EmptyState>
  );
}
