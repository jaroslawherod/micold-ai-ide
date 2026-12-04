// An opened session: a structured session's live transcript and composer (#2061 T053), or a terminal
// session's terminal, under a header with the session's name and actions.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useViewReport } from "../attention/useViewReport";
import { breadcrumb } from "../navigation/matches";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { TerminalView } from "../terminal/TerminalView";
import { TranscriptView } from "../transcript/TranscriptView";
import { EndSessionDialog } from "./EndSessionDialog";
import { type KeptTerminal, showTerminal } from "./keptTerminals";
import { sessionLabel } from "./label";
import { RenameDialog } from "./RenameDialog";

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

export function SessionContent({ sessionId, onEnded, focus = true }: { sessionId: SessionId; onEnded?: () => void; focus?: boolean }) {
  const t = useT();
  const theme = useTheme();
  const snapshot = useSnapshot((s) => s.snapshot);
  // The terminal sessions shown since this view opened stay mounted, hidden, so switching back keeps
  // their screen, up to a cap (keptTerminals.ts); only the shown one's stream is open (US1 scenario 7).
  const [visited, setVisited] = useState<KeptTerminal[]>([]);

  const sessions = snapshot?.sessions;
  const session = sessions?.find((s) => s.id === sessionId);
  const location = snapshot?.locations.find((l) => l.id === session?.locationId);
  const project = snapshot?.projects.find((p) => p.id === location?.projectId);
  const daemon = project?.daemonId;
  const projectId = project?.id;
  const terminal = session?.kind === "terminal";
  // A daemon that went away closes the transcript (the client API ends it); back online, a new view opens it.
  const status = snapshot?.daemons.find((d) => d.id === daemon)?.status;
  const online = status === "online";
  useViewReport(daemon, sessionId, online);

  useEffect(() => {
    if (!terminal || !daemon) return;
    const live = new Set(sessions?.map((s) => s.id));
    setVisited((v) => showTerminal(v, sessionId, daemon, (id) => live.has(id)));
    // Pruned when another session is shown; until then a gone one is only left out at render.
  }, [terminal, daemon, sessionId]);
  const place = snapshot && session ? breadcrumb(snapshot, sessionId) : undefined;
  const kept = visited.filter((v) => snapshot?.sessions.some((s) => s.id === v.id));

  return (
    <View testID="session-content" accessibilityLabel={t("session.content.label")} role="region" style={{ gap: spacing.md }}>
      {place ? (
        <Text testID="session-breadcrumb" variant="labelMedium" numberOfLines={1} accessibilityLabel={t("session.breadcrumb", { path: place })} style={{ color: theme.colors.onSurfaceVariant }}>
          {place}
        </Text>
      ) : null}
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text testID="session-title" variant="titleMedium" accessibilityRole="header" numberOfLines={1} style={{ flex: 1, minWidth: 0 }}>
          {session ? sessionLabel(session, t) : ""}
        </Text>
        {session?.reachable === false ? (
          <Text testID="session-unreachable" variant="labelMedium" style={{ color: theme.colors.error }}>
            {t("session.unreachable")}
          </Text>
        ) : null}
        {location && !location.isDefault ? <RenameAction daemon={daemon} sessionId={sessionId} current={session?.displayName ?? ""} /> : null}
        <EndSessionAction daemon={daemon} sessionId={sessionId} name={session ? sessionLabel(session, t) : ""} onEnded={onEnded} />
      </View>
      {kept.map((v) => (
        <TerminalView
          key={v.id}
          daemon={v.daemon}
          sessionId={v.id}
          active={terminal && v.id === sessionId}
          focus={focus}
          online={snapshot?.daemons.find((d) => d.id === v.daemon)?.status === "online"}
        />
      ))}
      {!terminal && daemon && projectId && session ? (
        online ? (
          <TranscriptView key={sessionId} daemon={daemon} project={projectId} sessionId={sessionId} {...(session.effort ? { effort: session.effort } : {})} {...(session.agents ? { agents: session.agents } : {})} />
        ) : (
          <Text testID="transcript-offline">{t(status === "needs-update" ? "transcript.daemonNeedsUpdate" : "transcript.daemonOffline")}</Text>
        )
      ) : null}
    </View>
  );
}
