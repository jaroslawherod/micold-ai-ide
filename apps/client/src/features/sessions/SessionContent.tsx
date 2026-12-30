// An opened session: a structured session's live transcript and composer (#2061 T053), or a terminal
// session's terminal. The top bar says which session it is and holds its actions (3069; a terminal's
// Paste among them, 2174 FR-029).
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { AppBanner } from "../../ui/AppBanner";
import { AppText } from "../../ui/AppText";
import { useOpenTokenUse } from "./tokenUse/open";
import type { OverflowMenuItem } from "../../ui/OverflowMenu";
import { sessionMark } from "../../ui/StateIndicator";
import { useBarPart } from "../platform/shell/barSlot";
import { choiceLabel, DEFAULT_EFFORT, effortLabel } from "./transcript/sessionChoices";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import type { MessageId } from "../../i18n/catalog";
import type { BindingNotice, LocationId, SessionId } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useViewReport } from "./attention/useViewReport";
import { breadcrumb } from "../platform/navigation/matches";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { locationTitle } from "../workspaces/worktreeLabel";
import { pasteInto, usePasteReady } from "./terminal/paste";
import { TranscriptView } from "./transcript/TranscriptView";
import { EndSessionDialog } from "./EndSessionDialog";
import { useKeptTerminals } from "./keptTerminals";
import { sessionLabel } from "./label";
import { RenameDialog } from "./RenameDialog";
import { companionOf, sessionDaemon, useSideBySide, TerminalPanes, usePanePair } from "./TerminalPanes";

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
  inDesk = false,
}: {
  sessionId: SessionId;
  /** The bar's back arrow, and the breadcrumb's project part: up to the list (2174 FR-006). */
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
  /** In the coordinator desk, which names what is shown and holds the way back itself (3069). */
  inDesk?: boolean;
}) {
  const t = useT();
  const mayChange = useMayChange();
  const { orchestrator } = useApi();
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
  const others = terminal ? (sessions ?? []).filter((s) => s.kind === "terminal" && s.id !== sessionId) : [];
  const pasteReady = usePasteReady(sessionId);
  const split = useSideBySide({ offered: !!terminal && wide, others, split: !!companion, onPick: (other) => setPair([sessionId, other]), onClose: () => setPair(null) });

  const openTokenUse = useOpenTokenUse();

  // The session's part of the top bar (3069 FR-003, FR-006, FR-008).
  const menu: OverflowMenuItem[] = [
    ...(terminal && mayChange && pasteReady ? [{ id: "terminal-paste", label: t("terminal.paste"), icon: "content-paste", onPress: () => pasteInto(sessionId) }] : []),
    ...split.items,
    ...(session ? [{ id: "token-use-action", label: t("tokenUse.menu"), icon: "chart-box-outline", onPress: () => openTokenUse({ kind: "session", id: sessionId }) }] : []),
    ...(daemon && mayChange
      ? [
          ...(location && !location.isDefault ? [{ id: "rename-session-action", label: t("session.rename.action"), icon: "pencil-outline", onPress: () => setAsking("rename") }] : []),
          { id: "restart-session-action", label: t("session.restart.action"), icon: "restart", onPress: () => restart() },
          { id: "end-session-action", label: t("session.end.action"), icon: "stop-circle-outline", destructive: true, onPress: () => setAsking("end") },
        ]
      : []),
  ];
  // A coordinator's own session on the desk runs on what the desk already says it runs on.
  const choices = session?.kind === "structured" && !(inDesk && coordinator !== undefined) ? t("session.details.choices", { model: choiceLabel(t, session.model, undefined), effort: effortLabel(t, session.effort ?? DEFAULT_EFFORT) }) : null;
  const env = session?.envReceived?.length ? t("session.envReceived", { names: session.envReceived.join(", ") }) : null;
  const mark = session ? sessionMark(session.state) : null;
  const name = session ? sessionLabel(session, t) : "";
  useBarPart("session", {
    subject: sessionId,
    ...(onBack && !inDesk ? { back: { label: t("session.back"), testID: "session-back", onPress: onBack } } : {}),
    ...(session && !inDesk
      ? {
          identity: {
            title: name,
            titleTestID: "session-title",
            ...(place ? { pathLabel: t("session.breadcrumb", { path: place }) } : {}),
            path: [
              ...(project ? [{ label: project.name, testID: "breadcrumb-project", icon: "folder-outline", ...(onBack ? { onPress: onBack } : {}) }] : []),
              ...(location ? [{ label: locationTitle(location, t), testID: "breadcrumb-worktree", menuLabel: t("changes.actionLabel", { name: locationTitle(location, t) }), icon: "file-compare", ...(onOpenChanges ? { onPress: () => onOpenChanges(location.id) } : {}) }] : []),
            ],
          },
        }
      : {}),
    // Still in the bar, unlike the sidebar's rows (#3104).
    ...(mark ? { state: { ...mark, label: t(mark.label), pulse: false } } : {}),
    ...(session?.reachable === false ? { notes: [{ testID: "session-unreachable", text: t("session.unreachable"), icon: "lan-disconnect", tone: "danger" as const }] } : {}),
    ...(choices || env
      ? {
          details: (
            <View style={{ gap: spacing.xs }}>
              {choices ? (
                <AppText role="caption" tone="muted" testID="session-choices">
                  {choices}
                </AppText>
              ) : null}
              {env ? (
                <AppText role="caption" tone="muted" testID="session-env-received">
                  {env}
                </AppText>
              ) : null}
            </View>
          ),
        }
      : {}),
    ...(menu.length ? { menu, menuLabel: t("session.menu") } : {}),
  });
  const notices = [
    restartFailure ? <AppBanner key="restart" testID="session-restart-failure" tone="error" text={t(restartFailure)} /> : null,
    // The daemon's own sentence: it names what is missing (the CLI, the folder) better than any
    // translated summary could, so it is shown after a translated lead (#2205).
    session?.state === "error" && session.startFailure ? <AppBanner key="start" testID="session-start-failure" tone="error" text={t("session.startFailure", { reason: session.startFailure })} /> : null,
    session?.bindingNotice ? <AppBanner key="binding" testID="session-binding-notice" tone="info" text={bindingNoticeText(session.bindingNotice, t)} /> : null,
  ];

  return (
    <View testID="session-content" accessibilityLabel={t("session.content.label")} role="region" style={{ flex: 1, minHeight: 0, gap: spacing.xs }}>
      {notices}
      {split.dialog}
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
          <TranscriptView key={sessionId} tight={tight} {...(onWantsHeight ? { onWantsHeight } : {})} {...(onFresh ? { onFresh } : {})} daemon={daemon} project={projectId} sessionId={sessionId} {...(session.model ? { model: session.model } : {})} {...(session.provider ? { provider: session.provider } : {})} {...(session.effort ? { effort: session.effort } : {})} {...(session.permissionMode ? { permissionMode: session.permissionMode } : {})} {...(session.autoUnavailable ? { autoUnavailable: true } : {})} {...(session.agents ? { agents: session.agents } : {})} sessionState={session.state} {...(coordinator !== undefined ? { coordinator } : {})} />
        ) : (
          <AppText testID="transcript-offline">{t(status === "needs-update" ? "transcript.daemonNeedsUpdate" : "transcript.daemonOffline")}</AppText>
        )
      ) : null}
    </View>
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
