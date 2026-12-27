// An opened session: a structured session's live transcript and composer (#2061 T053), or a terminal
// session's terminal, under a header with the session's name and actions (a terminal's Paste among
// them, 2174 FR-029).
import React, { useEffect, useState } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { BACK_ICON, IconAction } from "../../ui/IconAction";
import { OverflowMenu } from "../../ui/OverflowMenu";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import type { MessageId } from "../../i18n/catalog";
import { useFocusRing } from "../../platform/focusRing";
import type { BindingNotice, LocationId, SessionId } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { SESSION_LOW_HEIGHT } from "../../theme/layout";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useViewReport } from "./attention/useViewReport";
import { breadcrumb } from "../platform/navigation/matches";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { locationTitle } from "../workspaces/worktreeLabel";
import { TerminalPasteAction } from "./terminal/paste";
import { TranscriptView } from "./transcript/TranscriptView";
import { EndSessionDialog } from "./EndSessionDialog";
import { useKeptTerminals } from "./keptTerminals";
import { sessionLabel } from "./label";
import { RenameDialog } from "./RenameDialog";
import { companionOf, SideBySideAction, sessionDaemon, TerminalPanes, usePanePair } from "./TerminalPanes";

export function SessionContent({
  sessionId,
  onEnded,
  onOpenSession,
  onBack,
  onOpenChanges,
  focus = true,
  wide = true,
  tight = false,
  onWantsHeight,
  onFresh,
}: {
  sessionId: SessionId;
  /** The header's back arrow, and the breadcrumb's project part: up to the list (2174 FR-006). */
  onBack?: () => void;
  /** The breadcrumb's worktree part: that worktree's Changes. */
  onOpenChanges?: (location: LocationId) => void;
  onEnded?: () => void;
  /** Opens another session the usual way: the other of two panes, when it takes focus (M5g2). */
  onOpenSession?: (id: SessionId) => void;
  focus?: boolean;
  /** False in the narrow layout: one column has no room for two terminals, so no side by side (M5g2). */
  wide?: boolean;
  /** Little height is left for it (the phone's desk, #2989): the transcript gives up more of it. */
  tight?: boolean;
  /** See TranscriptView. */
  onWantsHeight?: (height: number) => void;
  onFresh?: (fresh: boolean) => void;
}) {
  const t = useT();
  const mayChange = useMayChange();
  const { orchestrator } = useApi();
  const theme = useTheme();
  const snapshot = useSnapshot((s) => s.snapshot);
  // The terminal sessions shown since sign-in stay kept, hidden, so switching back keeps
  // their screen, up to a cap (keptTerminals.ts); only the shown one's stream is open (US1 scenario 7).
  const [restartFailure, setRestartFailure] = useState<MessageId | null>(null);
  const [asking, setAsking] = useState<"end" | "rename" | null>(null);
  // A dialog open when the caller is lowered to viewer is closed, not kept to reappear on a raise.
  useEffect(() => {
    if (!mayChange) setAsking(null);
  }, [mayChange]);
  // A failed restart names the session it was asked for: switching sessions clears it.
  useEffect(() => {
    setRestartFailure(null);
  }, [sessionId]);
  const visited = useKeptTerminals((s) => s.kept);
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
    // The companion is kept too, before the open one, so the open one stays the most recent.
    useKeptTerminals.getState().show(sessionId, daemon, (id) => live.has(id), companionDaemon && companion ? { id: companion.id, daemon: companionDaemon } : undefined);
    // An ended session is pruned by the snapshot provider (SnapshotProvider.tsx), on any page; a gone one is also left out at render.
  }, [terminal, daemon, sessionId, companion?.id, companionDaemon]);
  const restart = () => {
    if (!daemon) return;
    setRestartFailure(null);
    orchestrator.restartSession({ daemon, session: sessionId }).catch((err: unknown) => setRestartFailure(errorKeyOf(err)));
  };
  // A coordinator's own session, also when it is opened from All sessions (#3030 FR-006).
  const coordinator = snapshot?.coordinators?.find((c) => c.runtime.session === sessionId)?.name;
  const place = snapshot && session ? breadcrumb(snapshot, sessionId, (l) => locationTitle(l, t)) : undefined;
  const kept = visited.filter((v) => snapshot?.sessions.some((s) => s.id === v.id));
  // In very little height the desk's own header says where one is, and the row's actions are in All sessions,
  // whose header has the way back and stays. By this view's height, which its parent gives it, so it cannot flip.
  const [height, setHeight] = useState<number | undefined>(undefined);
  const headless = height !== undefined && height < SESSION_LOW_HEIGHT && !onBack && session?.kind === "structured" && session.reachable !== false;
  const others = terminal ? (sessions ?? []).filter((s) => s.kind === "terminal" && s.id !== sessionId) : [];

  return (
    <View testID="session-content" accessibilityLabel={t("session.content.label")} role="region" onLayout={(e) => setHeight(e.nativeEvent.layout.height)} style={{ flex: 1, minHeight: 0, gap: spacing.xs }}>
      {headless ? null : <View testID="session-header" style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        {onBack ? <IconAction icon={BACK_ICON} mirrored label={t("session.back")} onPress={onBack} testID="session-back" /> : null}
        <View
          testID="breadcrumb"
          role="navigation"
          accessibilityLabel={place ? t("session.breadcrumb", { path: place }) : undefined}
          style={{ flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: spacing.xs }}
        >
          {project ? <Crumb testID="breadcrumb-project" label={project.name} onPress={onBack} /> : null}
          {project ? <Separator /> : null}
          {location ? <Crumb testID="breadcrumb-worktree" label={locationTitle(location, t)} onPress={onOpenChanges ? () => onOpenChanges(location.id) : undefined} /> : null}
          {location ? <Separator /> : null}
          <Text testID="session-title" variant="titleMedium" accessibilityRole="header" numberOfLines={1} style={{ flexShrink: 1, minWidth: 0 }}>
            {session ? sessionLabel(session, t) : ""}
          </Text>
        </View>
        {session?.reachable === false ? (
          <Text testID="session-unreachable" variant="labelMedium" style={{ color: theme.colors.error }}>
            {t("session.unreachable")}
          </Text>
        ) : null}
        {terminal && mayChange ? <TerminalPasteAction sessionId={sessionId} /> : null}
        {terminal && wide ? <SideBySideAction others={others} split={!!companion} onPick={(other) => setPair([sessionId, other])} onClose={() => setPair(null)} /> : null}
        {daemon && mayChange ? (
          <OverflowMenu
            label={t("session.menu")}
            testID="session-menu"
            items={[
              ...(location && !location.isDefault ? [{ id: "rename-session-action", label: t("session.rename.action"), icon: "pencil-outline", onPress: () => setAsking("rename") }] : []),
              { id: "restart-session-action", label: t("session.restart.action"), icon: "restart", onPress: () => restart() },
              { id: "end-session-action", label: t("session.end.action"), icon: "stop-circle-outline", destructive: true, onPress: () => setAsking("end") },
            ]}
          />
        ) : null}
      </View>}
      {restartFailure ? (
        <Text testID="session-restart-failure" accessibilityRole="alert" variant="bodyMedium" style={{ color: theme.colors.error }}>
          {t(restartFailure)}
        </Text>
      ) : null}
      {session?.state === "error" && session.startFailure ? (
        // The daemon's own sentence: it names what is missing (the CLI, the folder) better than any
        // translated summary could, so it is shown after a translated lead (#2205).
        <Text testID="session-start-failure" variant="bodyMedium" selectable style={{ color: theme.colors.error }}>
          {t("session.startFailure", { reason: session.startFailure })}
        </Text>
      ) : null}
      {session?.envReceived?.length ? (
        <Text testID="session-env-received" variant="labelSmall">
          {t("session.envReceived", { names: session.envReceived.join(", ") })}
        </Text>
      ) : null}
      {session?.bindingNotice ? (
        <Text testID="session-binding-notice" variant="labelSmall">
          {bindingNoticeText(session.bindingNotice, t)}
        </Text>
      ) : null}
      {daemon && mayChange && asking === "end" ? (
        <EndSessionDialog
          visible
          daemon={daemon}
          session={sessionId}
          name={session ? sessionLabel(session, t) : ""}
          onDismiss={() => setAsking(null)}
          onEnded={() => {
            setAsking(null);
            onEnded?.();
          }}
        />
      ) : null}
      {daemon && mayChange && asking === "rename" ? (
        <RenameDialog visible daemon={daemon} session={sessionId} current={session?.displayName ?? ""} onDismiss={() => setAsking(null)} onRenamed={() => setAsking(null)} />
      ) : null}
      <TerminalPanes
        kept={kept}
        active={terminal ? sessionId : undefined}
        companion={companion}
        sessions={sessions}
        daemonStatus={(d) => snapshot?.daemons.find((x) => x.id === d)?.status}
        focus={focus}
        {...(onOpenSession ? { onOpenSession } : {})}
      />
      {!terminal && daemon && projectId && session ? (
        online ? (
          <TranscriptView key={sessionId} tight={tight} {...(onWantsHeight ? { onWantsHeight } : {})} {...(onFresh ? { onFresh } : {})} title={sessionLabel(session, t)} daemon={daemon} project={projectId} sessionId={sessionId} {...(session.model ? { model: session.model } : {})} {...(session.provider ? { provider: session.provider } : {})} {...(session.effort ? { effort: session.effort } : {})} {...(session.permissionMode ? { permissionMode: session.permissionMode } : {})} {...(session.autoUnavailable ? { autoUnavailable: true } : {})} {...(session.agents ? { agents: session.agents } : {})} sessionState={session.state} {...(coordinator !== undefined ? { coordinator } : {})} />
        ) : (
          <Text testID="transcript-offline">{t(status === "needs-update" ? "transcript.daemonNeedsUpdate" : "transcript.daemonOffline")}</Text>
        )
      ) : null}
    </View>
  );
}

/** A breadcrumb part that opens what it names, as a link. */
function Crumb({ label, onPress, testID }: { label: string; onPress?: () => void; testID: string }) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  if (!onPress) {
    return (
      <Text testID={testID} variant="labelLarge" numberOfLines={1} style={{ flexShrink: 2, minWidth: 0, color: theme.colors.onSurfaceVariant }}>
        {label}
      </Text>
    );
  }
  return (
    <Pressable testID={testID} accessibilityRole="link" accessibilityLabel={label} onPress={onPress} onFocus={ring.onFocus} onBlur={ring.onBlur} style={[{ flexShrink: 2, minWidth: 0, borderRadius: 4 }, ring.style]}>
      <Text variant="labelLarge" numberOfLines={1} style={{ color: theme.colors.primary }}>
        {label}
      </Text>
    </Pressable>
  );
}

function Separator() {
  const theme = useTheme();
  return (
    <Text variant="labelLarge" aria-hidden style={{ color: theme.colors.onSurfaceVariant }}>
      ›
    </Text>
  );
}

/** The notice line for a session's binding notice (#2630, FR-010): names and files only. */
function bindingNoticeText(n: BindingNotice, t: ReturnType<typeof useT>): string {
  switch (n.kind) {
    case "disabled":
      return t("session.bindingNotice.disabled");
    case "unsupported":
      return t("session.bindingNotice.unsupported", { reason: n.reason });
    case "name_taken":
      return t("session.bindingNotice.nameTaken", { file: n.file });
    case "server_unavailable":
      return t("session.bindingNotice.serverUnavailable");
    case "write_failed":
      return t("session.bindingNotice.writeFailed", { error: n.error });
    case "unbound_at_start":
      return t("session.bindingNotice.unboundAtStart");
    case "relay_unavailable":
      return t("session.bindingNotice.relayUnavailable", { upstreams: n.upstreams.join(", ") });
    default:
      // A kind from a newer daemon: still say that tools are missing.
      return t("session.bindingNotice.other");
  }
}
