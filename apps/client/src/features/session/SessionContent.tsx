// An opened session's structured content (FR-014b): a snapshot read when the session is opened, with
// a translated refresh action; nothing streams. Loading, empty, failed (translated by error code)
// and truncated entries each have their own line.
import React, { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import { assertNever, type ContentEntry, type DaemonId, type SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { TerminalView } from "../terminal/TerminalView";
import { EndSessionDialog } from "./EndSessionDialog";
import { sessionLabel } from "./label";
import { RenameDialog } from "./RenameDialog";
import { errorKeyOf } from "./errors";

type Load = { status: "loading" } | { status: "ready"; entries: ContentEntry[] } | { status: "failed"; reason: MessageId };

const ROLE: Record<ContentEntry["role"], MessageId> = {
  user: "session.role.user",
  assistant: "session.role.assistant",
  system: "session.role.system",
};

function kindLabel(kind: ContentEntry["kind"]): MessageId | null {
  switch (kind) {
    case "text":
      return null;
    case "tool_call":
      return "session.entry.toolCall";
    case "tool_result":
      return "session.entry.toolResult";
    case "status":
      return "session.entry.status";
    default:
      return assertNever(kind);
  }
}

function Entry({ entry }: { entry: ContentEntry }) {
  const t = useT();
  const theme = useTheme();
  const kind = kindLabel(entry.kind);
  return (
    <View testID="content-entry" accessible style={{ gap: spacing.xs }}>
      <Text variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
        {t(ROLE[entry.role])}
        {kind ? ` · ${t(kind)}` : ""}
      </Text>
      <Text variant="bodyMedium" selectable>
        {entry.text}
      </Text>
      {entry.truncated ? (
        <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {t("session.content.truncated")}
        </Text>
      ) : null}
    </View>
  );
}

/** The session header's "End session" action and its confirmation (#2061 US1 scenario 6). */
export function EndSessionAction({ daemon, sessionId, name, onEnded }: { daemon?: DaemonId; sessionId: SessionId; name: string; onEnded?: () => void }) {
  const t = useT();
  const [asking, setAsking] = useState(false);
  if (!daemon) return null;
  return (
    <>
      <Button testID="end-session-action" mode="outlined" compact onPress={() => setAsking(true)} accessibilityLabel={t("session.end.action")}>
        {t("session.end.action")}
      </Button>
      {asking ? (
        <EndSessionDialog
          visible
          daemon={daemon}
          session={sessionId}
          name={name}
          onDismiss={() => setAsking(false)}
          onEnded={() => {
            setAsking(false);
            onEnded?.();
          }}
        />
      ) : null}
    </>
  );
}

/** The session header's "Rename" action and its dialog (#2061 FR-013). */
export function RenameAction({ daemon, sessionId, current }: { daemon?: DaemonId; sessionId: SessionId; current: string }) {
  const t = useT();
  const [asking, setAsking] = useState(false);
  if (!daemon) return null;
  return (
    <>
      <Button testID="rename-session-action" mode="outlined" compact onPress={() => setAsking(true)} accessibilityLabel={t("session.rename.action")}>
        {t("session.rename.action")}
      </Button>
      {asking ? (
        <RenameDialog visible daemon={daemon} session={sessionId} current={current} onDismiss={() => setAsking(false)} onRenamed={() => setAsking(false)} />
      ) : null}
    </>
  );
}

export function SessionContent({ sessionId, onEnded }: { sessionId: SessionId; onEnded?: () => void }) {
  const t = useT();
  const theme = useTheme();
  const { orchestrator } = useApi();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [load, setLoad] = useState<Load>({ status: "loading" });
  // Every terminal session shown since this view opened stays mounted, hidden, so switching back
  // keeps its screen; only the shown one's stream is open (US1 scenario 7).
  const [visited, setVisited] = useState<{ id: SessionId; daemon: DaemonId }[]>([]);

  const session = snapshot?.sessions.find((s) => s.id === sessionId);
  const location = snapshot?.locations.find((l) => l.id === session?.locationId);
  const project = snapshot?.projects.find((p) => p.id === location?.projectId);
  const daemon = project?.daemonId;
  const projectId = project?.id;
  const terminal = session?.kind === "terminal";

  const read = useCallback(() => {
    if (!daemon || !projectId || terminal) return () => undefined;
    let current = true;
    setLoad({ status: "loading" });
    orchestrator.readSession({ daemon, project: projectId, session: sessionId }).then(
      (entries) => current && setLoad({ status: "ready", entries }),
      (err: unknown) => current && setLoad({ status: "failed", reason: errorKeyOf(err) }),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon, projectId, sessionId, terminal]);
  useEffect(read, [read]);
  useEffect(() => {
    if (!terminal || !daemon) return;
    setVisited((v) => (v.some((x) => x.id === sessionId) ? v : [...v, { id: sessionId, daemon }]));
  }, [terminal, daemon, sessionId]);
  const kept = visited.filter((v) => snapshot?.sessions.some((s) => s.id === v.id));

  return (
    <View testID="session-content" accessibilityLabel={t("session.content.label")} role="region" style={{ gap: spacing.md }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text testID="session-title" variant="titleMedium" accessibilityRole="header" numberOfLines={1} style={{ flex: 1, minWidth: 0 }}>
          {session ? sessionLabel(session, t) : ""}
        </Text>
        {session?.reachable === false ? (
          <Text testID="session-unreachable" variant="labelMedium" style={{ color: theme.colors.error }}>
            {t("session.unreachable")}
          </Text>
        ) : null}
        {terminal ? null : (
          <Button mode="outlined" compact onPress={read} accessibilityLabel={t("session.refresh")}>
            {t("session.refresh")}
          </Button>
        )}
        {location && !location.isDefault ? <RenameAction daemon={daemon} sessionId={sessionId} current={session?.displayName ?? ""} /> : null}
        <EndSessionAction daemon={daemon} sessionId={sessionId} name={session ? sessionLabel(session, t) : ""} onEnded={onEnded} />
      </View>
      {kept.map((v) => (
        <TerminalView key={v.id} daemon={v.daemon} sessionId={v.id} active={terminal && v.id === sessionId} />
      ))}
      {terminal ? null : <StructuredBody load={load} />}
    </View>
  );
}

function StructuredBody({ load }: { load: Load }) {
  const t = useT();
  return (
    <>
      {load.status === "loading" ? <Text>{t("session.content.loading")}</Text> : null}
      {load.status === "failed" ? (
        <View accessible accessibilityRole="alert" style={{ gap: spacing.xs }}>
          <Text>{t("session.content.failed")}</Text>
          <Text variant="bodySmall">{t(load.reason)}</Text>
        </View>
      ) : null}
      {load.status === "ready" && load.entries.length === 0 ? <Text>{t("session.content.empty")}</Text> : null}
      {load.status === "ready" ? load.entries.map((e) => <Entry key={e.seq} entry={e} />) : null}
    </>
  );
}
