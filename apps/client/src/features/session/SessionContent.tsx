// An opened session: a structured session's live transcript and composer (#2061 T053), or a terminal
// session's terminal, under a header with the session's name and actions (a terminal's Paste among
// them, 2174 FR-029).
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useViewReport } from "../attention/useViewReport";
import { breadcrumb } from "../navigation/matches";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { TerminalPasteAction } from "../terminal/paste";
import { TranscriptView } from "../transcript/TranscriptView";
import { EndSessionDialog } from "./EndSessionDialog";
import { type KeptTerminal, showTerminal } from "./keptTerminals";
import { sessionLabel } from "./label";
import { RenameDialog } from "./RenameDialog";
import { companionOf, SideBySideAction, sessionDaemon, TerminalPanes, usePanePair } from "./TerminalPanes";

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

export function SessionContent({
  sessionId,
  onEnded,
  onOpenSession,
  focus = true,
  wide = true,
}: {
  sessionId: SessionId;
  onEnded?: () => void;
  /** Opens another session the usual way: the other of two panes, when it takes focus (M5g2). */
  onOpenSession?: (id: SessionId) => void;
  focus?: boolean;
  /** False in the narrow layout: one column has no room for two terminals, so no side by side (M5g2). */
  wide?: boolean;
}) {
  const t = useT();
  const theme = useTheme();
  const snapshot = useSnapshot((s) => s.snapshot);
  // The terminal sessions shown since this view opened stay mounted, hidden, so switching back keeps
  // their screen, up to a cap (keptTerminals.ts); only the shown one's stream is open (US1 scenario 7).
  const [visited, setVisited] = useState<KeptTerminal[]>([]);
  // Two terminal sessions side by side (M5g2): shown while the open session is one of them.
  const { pair, setPair } = usePanePair();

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
  // Side by side only in the wide layout, and only with a companion whose daemon is known (it could
  // not be kept otherwise, leaving one pane under a split header).
  const paired = wide ? companionOf(pair, sessionId, sessions) : undefined;
  const companionDaemon = paired ? sessionDaemon(snapshot, paired.id) : undefined;
  const companion = companionDaemon ? paired : undefined;

  useEffect(() => {
    if (!terminal || !daemon) return;
    const live = new Set(sessions?.map((s) => s.id));
    const isLive = (id: SessionId) => live.has(id);
    setVisited((v) => {
      // The companion is kept too, before the open one, so the open one stays the most recent.
      const next = companionDaemon && companion ? showTerminal(v, companion.id, companionDaemon, isLive) : v;
      return showTerminal(next, sessionId, daemon, isLive);
    });
    // Pruned when another session is shown; until then a gone one is only left out at render.
  }, [terminal, daemon, sessionId, companion?.id, companionDaemon]);
  const place = snapshot && session ? breadcrumb(snapshot, sessionId) : undefined;
  const kept = visited.filter((v) => snapshot?.sessions.some((s) => s.id === v.id));
  const others = terminal ? (sessions ?? []).filter((s) => s.kind === "terminal" && s.id !== sessionId) : [];

  return (
    <View testID="session-content" accessibilityLabel={t("session.content.label")} role="region" style={{ flex: 1, minHeight: 0, gap: spacing.md }}>
      {place ? (
        <Text testID="session-breadcrumb" variant="labelMedium" numberOfLines={1} accessibilityLabel={t("session.breadcrumb", { path: place })} style={{ color: theme.colors.onSurfaceVariant }}>
          {place}
        </Text>
      ) : null}
      <View testID="session-header" style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text testID="session-title" variant="titleMedium" accessibilityRole="header" numberOfLines={1} style={{ flex: 1, minWidth: 0 }}>
          {session ? sessionLabel(session, t) : ""}
        </Text>
        {session?.reachable === false ? (
          <Text testID="session-unreachable" variant="labelMedium" style={{ color: theme.colors.error }}>
            {t("session.unreachable")}
          </Text>
        ) : null}
        {terminal ? <TerminalPasteAction sessionId={sessionId} /> : null}
        {terminal && wide ? <SideBySideAction others={others} split={!!companion} onPick={(other) => setPair([sessionId, other])} onClose={() => setPair(null)} /> : null}
        {location && !location.isDefault ? <RenameAction daemon={daemon} sessionId={sessionId} current={session?.displayName ?? ""} /> : null}
        <EndSessionAction daemon={daemon} sessionId={sessionId} name={session ? sessionLabel(session, t) : ""} onEnded={onEnded} />
      </View>
      {session?.envReceived?.length ? (
        <Text testID="session-env-received" variant="labelSmall">
          {t("session.envReceived", { names: session.envReceived.join(", ") })}
        </Text>
      ) : null}
      <TerminalPanes
        kept={kept}
        active={terminal ? sessionId : undefined}
        companion={companion}
        sessions={sessions}
        online={(d) => snapshot?.daemons.find((x) => x.id === d)?.status === "online"}
        focus={focus}
        {...(onOpenSession ? { onOpenSession } : {})}
      />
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
