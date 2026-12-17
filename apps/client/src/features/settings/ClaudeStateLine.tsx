// A daemon's Claude Code sign-in state in its Settings row (#1952 US2; FR-007, FR-011): signed in
// with the method, not signed in, or unknown with the reason; a daemon that never reported is
// unknown, never signed in. A check older than the freshness bound shows when it ran and offers a
// refresh, which runs the check again on the daemon. The docs link is always there.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import { assertNever, type ClaudeMethod, type ClaudeStateReport, type ClaudeUnknownReason, type DaemonId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { DocsLink } from "../../components/DocsLink";
import { RelativeTime } from "../../components/RelativeTime";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { CLAUDE_SETUP_DOCS_URL } from "../../platform/docs";
import { useNow } from "../../platform/useNow";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";

/** How old a check may be before the row shows its time and a refresh (FR-011): five minutes. */
export const CLAUDE_STATE_FRESH_SECS = 5 * 60;

/** What a daemon that never reported reads as. */
const NOT_REPORTED: ClaudeStateReport = { state: "unknown", reason: "not checked", checked_at: 0 };

export interface ClaudeStateLineProps {
  daemon: DaemonId;
  name: string;
  /** The last report the orchestrator holds; absent when the daemon never reported. */
  report: ClaudeStateReport | undefined;
  /** The check runs on the daemon, so only a linked one can be asked. */
  online: boolean;
}

export function ClaudeStateLine({ daemon, name, report, online }: ClaudeStateLineProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const [checked, setChecked] = useState<ClaudeStateReport | undefined>(undefined);
  // A new report from the details list replaces an older refresh answer.
  useEffect(() => setChecked(undefined), [report]);
  const shown = checked ?? report ?? NOT_REPORTED;
  const now = useNow() / 1000;
  const stale = shown.checked_at === 0 || now - shown.checked_at > CLAUDE_STATE_FRESH_SECS;
  return (
    <View style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, flexWrap: "wrap" }}>
        <Text variant="bodySmall" testID={`daemon-claude-${daemon}`}>
          {stateText(t, shown)}
        </Text>
        {stale && shown.checked_at > 0 ? (
          <>
            <Text variant="bodySmall">· {t("settings.daemons.claude.checked")}</Text>
            <RelativeTime at={shown.checked_at * 1000} testID={`daemon-claude-checked-${daemon}`} />
          </>
        ) : null}
        {stale ? (
          <Button compact disabled={busy || !online} onPress={() => run(() => orchestrator.refreshClaudeState(daemon), setChecked)} accessibilityLabel={t("settings.daemons.claude.refresh", { name })}>
            {t("settings.daemons.claude.refreshShort")}
          </Button>
        ) : null}
      </View>
      <DocsLink url={CLAUDE_SETUP_DOCS_URL} label={t("claude.setupDocs")} testID={`daemon-claude-docs-${daemon}`} />
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
    </View>
  );
}

type Translate = ReturnType<typeof useT>;

function stateText(t: Translate, report: ClaudeStateReport): string {
  switch (report.state) {
    case "signed_in":
      return report.method ? t("settings.daemons.claude.signedInWith", { method: t(methodLabel(report.method)) }) : t("settings.daemons.claude.signedIn");
    case "signed_out":
      return t("settings.daemons.claude.signedOut");
    case "unknown":
      return t("settings.daemons.claude.unknown", { reason: t(reasonLabel(report.reason ?? "not checked")) });
    default:
      return assertNever(report.state);
  }
}

function methodLabel(method: ClaudeMethod): MessageId {
  switch (method) {
    case "own_sign_in":
      return "settings.daemons.claude.method.ownSignIn";
    case "api_key":
      return "settings.daemons.claude.method.apiKey";
    case "bedrock":
      return "settings.daemons.claude.method.bedrock";
    case "vertex":
      return "settings.daemons.claude.method.vertex";
    case "foundry":
      return "settings.daemons.claude.method.foundry";
    default:
      return assertNever(method);
  }
}

function reasonLabel(reason: ClaudeUnknownReason): MessageId {
  switch (reason) {
    case "not installed":
      return "settings.daemons.claude.reason.notInstalled";
    case "timed out":
      return "settings.daemons.claude.reason.timedOut";
    case "unrecognised output":
      return "settings.daemons.claude.reason.unrecognisedOutput";
    case "not checked":
      return "settings.daemons.claude.reason.notChecked";
    case "provider route not verifiable":
      return "settings.daemons.claude.reason.providerNotVerifiable";
    default:
      return assertNever(reason);
  }
}
