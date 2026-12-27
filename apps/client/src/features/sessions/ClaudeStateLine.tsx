// A daemon's Claude Code sign-in state in its Settings row (#1952 US2; FR-007, FR-011): signed in
// with the method, not signed in, or unknown with the reason; a daemon that never reported is
// unknown, never signed in. A check older than the freshness bound shows when it ran; a refresh,
// which runs the check again on the daemon, is offered then and whenever the state is not signed in,
// on a daemon that announces it can check. The docs link is always there. The age of a reported
// check compares the daemon's stamp with this browser's clock, as every other server time here does;
// a check this row just ran counts from when its answer came, so a skewed daemon clock cannot keep it
// stale.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { assertNever, type ClaudeMethod, type ClaudeStateReport, type ClaudeUnknownReason, type DaemonId } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { DocsLink } from "../../ui/DocsLink";
import { RelativeTime } from "../../ui/RelativeTime";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { CLAUDE_SETUP_DOCS_URL } from "../../platform/docs";
import { useNow } from "../../platform/useNow";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { AppButton, AppText } from "../../ui";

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
  /** Whether the daemon announces `claude-state/1`: an older one cannot run the check on request. */
  canCheck: boolean;
}

/** An answer to this row's own refresh, with the browser time it came. */
interface Checked {
  report: ClaudeStateReport;
  at: number;
}

export function ClaudeStateLine({ daemon, name, report, online, canCheck }: ClaudeStateLineProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useRequest();
  const [checked, setChecked] = useState<Checked | undefined>(undefined);
  // A new report from the details list replaces an older refresh answer, and its failure.
  useEffect(() => {
    setChecked(undefined);
    clear();
  }, [report, clear]);
  const shown = checked?.report ?? report ?? NOT_REPORTED;
  const checkedAt = checked ? checked.at : shown.checked_at;
  const now = useNow() / 1000;
  const stale = checkedAt === 0 || now - checkedAt > CLAUDE_STATE_FRESH_SECS;
  const offerCheck = canCheck && (stale || shown.state !== "signed_in");
  return (
    <View style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, flexWrap: "wrap" }}>
        <AppText role="caption" tone="muted" testID={`daemon-claude-${daemon}`}>
          {stateText(t, shown)}
        </AppText>
        {stale && checkedAt > 0 ? (
          <>
            <AppText role="caption" tone="muted">· {t("settings.daemons.claude.checked")}</AppText>
            <RelativeTime at={checkedAt * 1000} testID={`daemon-claude-checked-${daemon}`} />
          </>
        ) : null}
        {offerCheck ? (
          <AppButton label={t("settings.daemons.claude.refreshShort")} compact disabled={busy || !online} onPress={() => run(() => orchestrator.refreshClaudeState(daemon), (next) => setChecked({ report: next, at: Date.now() / 1000 }))} accessibilityLabel={t("settings.daemons.claude.refresh", { name })} />
        ) : null}
      </View>
      <DocsLink url={CLAUDE_SETUP_DOCS_URL} label={t("claude.setupDocs")} testID={`daemon-claude-docs-${daemon}`} />
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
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
