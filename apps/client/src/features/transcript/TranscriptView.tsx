// A structured session's live transcript and its prompt composer (#2061 T052, US3 scenario 1). It
// follows the transcript while shown (stream.ts merges), opens again after a reset or a reconnect,
// and says when it is opening, refused, lost or ended. Tool calls and results start collapsed. A
// subagent run's entries show under its call, folded until opened (#2061 T268, spawnTree.ts).
import React, { useEffect, useState } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { assertNever, type AgentRow, type ContentEntry, type DaemonId, type ProjectId, type SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { monoFamily } from "../../platform/fonts";
import { spacing } from "../../theme/tokens.generated";
import { streamRefusalMessage } from "../session/errors";
import { Composer } from "./Composer";
import { EffortPicker } from "./EffortPicker";
import { PermissionCard } from "./PermissionCard";
import { Markdown } from "./Markdown";
import { TranscriptHeader } from "./TranscriptHeader";
import { spawnTree } from "./spawnTree";
import { usageOf } from "./usage";
import { initialTranscript, onTranscriptEvent, reopenTranscript, type TranscriptState } from "./stream";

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
  const [open, setOpen] = useState(false);
  const kind = kindLabel(entry.kind);
  const tool = entry.kind === "tool_call" || entry.kind === "tool_result";
  const muted = { color: theme.colors.onSurfaceVariant };
  const truncated = entry.truncated ? (
    <Text variant="bodySmall" style={muted}>
      {t("session.content.truncated")}
    </Text>
  ) : null;
  if (entry.kind === "status") {
    return (
      <View testID="transcript-entry" accessible style={{ gap: spacing.xs }}>
        <Text variant="bodySmall" style={{ ...muted, fontStyle: "italic" }} selectable>
          {entry.text}
        </Text>
        {truncated}
      </View>
    );
  }
  return (
    <View testID="transcript-entry" style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text variant="labelSmall" style={muted}>
          {t(ROLE[entry.role])}
          {kind ? ` · ${t(kind)}` : ""}
        </Text>
        {tool ? (
          <Pressable
            accessibilityRole="button"
            accessibilityState={{ expanded: open }}
            accessibilityLabel={t(open ? "transcript.collapse" : "transcript.expand")}
            onPress={() => setOpen((o) => !o)}
          >
            <Text variant="labelSmall" style={{ color: theme.colors.primary }}>
              {t(open ? "transcript.collapse" : "transcript.expand")}
            </Text>
          </Pressable>
        ) : null}
      </View>
      {tool ? (
        open ? (
          <Text variant="bodySmall" selectable style={{ fontFamily: monoFamily }}>
            {entry.text}
          </Text>
        ) : null
      ) : (
        <Markdown source={entry.text} />
      )}
      {truncated}
    </View>
  );
}

/** A run's entries under its call: folded until opened. It opens whenever one of its calls starts
 * waiting on a permission prompt, and stays open after the answer until the user folds it. */
function RunFold({ count, pending, children }: { count: number; pending: boolean; children: () => React.ReactNode }) {
  const t = useT();
  const theme = useTheme();
  const [open, setOpen] = useState(pending);
  useEffect(() => {
    if (pending) setOpen(true);
  }, [pending]);
  if (count === 0) return null;
  const label = open ? t("spawn.hide") : t("spawn.show", { count });
  return (
    <View style={{ gap: spacing.sm }}>
      <Pressable accessibilityRole="button" accessibilityState={{ expanded: open }} accessibilityLabel={label} onPress={() => setOpen(!open)}>
        <Text variant="labelSmall" style={{ color: theme.colors.primary }}>
          {label}
        </Text>
      </Pressable>
      {open ? <View style={{ gap: spacing.md, marginStart: spacing.md, paddingStart: spacing.sm, borderStartWidth: 1, borderStartColor: theme.colors.outlineVariant }}>{children()}</View> : null}
    </View>
  );
}

const NOTICE: Partial<Record<TranscriptState["connection"], MessageId>> = {
  opening: "transcript.opening",
  disconnected: "transcript.disconnected",
  refused: "transcript.refused",
  closed: "transcript.closed",
};

export interface TranscriptViewProps {
  daemon: DaemonId;
  project: ProjectId;
  sessionId: SessionId;
  /** The session row's effort level; absent is the agent's default (#2061 T057). */
  effort?: string;
  /** The session row's subagent runs (#2061 T059). */
  agents?: readonly AgentRow[];
}

const NO_AGENTS: readonly AgentRow[] = [];

export function TranscriptView({ daemon, project, sessionId, effort, agents = NO_AGENTS }: TranscriptViewProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const [state, setState] = useState<TranscriptState>(initialTranscript);
  const [connected, setConnected] = useState(() => orchestrator.connection.get().kind === "connected");

  useEffect(() => {
    let current = initialTranscript();
    let handle: ReturnType<typeof orchestrator.openTranscript> | null = null;
    let off: (() => void) | null = null;
    const apply = (next: TranscriptState) => {
      current = next;
      setState(next);
    };
    const open = () => {
      off?.();
      handle?.close();
      const h = orchestrator.openTranscript({ daemon, project, session: sessionId });
      handle = h;
      off = h.onEvent((event) => {
        if (handle !== h) return;
        const step = onTranscriptEvent(current, event);
        apply(step.state);
        if (step.reopen) open();
      });
    };
    apply(initialTranscript());
    open();
    const offConnection = orchestrator.connection.subscribe((c) => {
      setConnected(c.kind === "connected");
      // Back from a drop: open again, also after a refusal that a new connection may clear.
      if (c.kind !== "connected" || (current.connection !== "disconnected" && current.connection !== "refused")) return;
      apply(reopenTranscript(current));
      open();
    });
    return () => {
      offConnection();
      off?.();
      handle?.close();
      handle = null;
    };
  }, [orchestrator, daemon, project, sessionId]);

  const notice = NOTICE[state.connection];
  const answerable = connected && state.connection === "live";
  // Each prompt under its tool call; one whose call is not shown (yet) after the entries.
  const calls = new Set(state.entries.flatMap((e) => (e.kind === "tool_call" && e.tool_use_id ? [e.tool_use_id] : [])));
  const card = (h: (typeof state.prompts)[number]) => <PermissionCard key={`prompt-${h.prompt.id}`} daemon={daemon} sessionId={sessionId} held={h} enabled={answerable} />;
  const under = (toolUseId: string | null | undefined) => (toolUseId ? state.prompts.filter((h) => h.prompt.tool_use_id === toolUseId).map(card) : null);
  const loose = state.prompts.filter((h) => !h.prompt.tool_use_id || !calls.has(h.prompt.tool_use_id));
  const tree = spawnTree(state.entries);
  const waiting = new Set(state.prompts.flatMap((h) => (!h.resolution && h.prompt.tool_use_id ? [h.prompt.tool_use_id] : [])));
  const holdsPending = (run: string): boolean => tree.entriesOf(run).some((e) => e.kind === "tool_call" && !!e.tool_use_id && (waiting.has(e.tool_use_id) || (tree.isRun(e) && holdsPending(e.tool_use_id))));
  const flow = (list: readonly ContentEntry[]): React.ReactNode =>
    list.map((e) => (
      <React.Fragment key={e.seq}>
        <Entry entry={e} />
        {e.kind === "tool_call" ? under(e.tool_use_id) : null}
        {e.tool_use_id && tree.isRun(e) ? (
          <RunFold count={tree.entriesOf(e.tool_use_id).length} pending={holdsPending(e.tool_use_id)}>
            {() => flow(tree.entriesOf(e.tool_use_id!))}
          </RunFold>
        ) : null}
      </React.Fragment>
    ));
  return (
    <View testID="transcript-view" accessibilityLabel={t("transcript.label")} role="log" style={{ gap: spacing.md }}>
      <EffortPicker daemon={daemon} sessionId={sessionId} effort={effort} enabled={connected} />
      <TranscriptHeader usage={usageOf(state.entries)} agents={agents} runs={tree.roots} />
      {flow(tree.main)}
      {loose.map(card)}
      {state.connection === "live" && state.entries.length === 0 ? <Text>{t("session.content.empty")}</Text> : null}
      {notice ? (
        <View accessible accessibilityRole={state.connection === "opening" ? undefined : "alert"} style={{ gap: spacing.xs }}>
          <Text>{t(notice)}</Text>
          {state.refused ? <Text variant="bodySmall">{t(streamRefusalMessage(state.refused.code, state.refused.reason))}</Text> : null}
        </View>
      ) : null}
      <Composer daemon={daemon} sessionId={sessionId} enabled={connected && state.connection !== "closed"} connected={connected} />
    </View>
  );
}
