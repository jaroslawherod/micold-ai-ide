// A structured session's live transcript and its prompt composer (#2061 T052, US3 scenario 1). It
// follows the transcript while shown (stream.ts merges), opens again after a reset or a reconnect,
// and says when it is opening, refused, lost or ended. Tool calls and results start collapsed. A
// subagent run's entries show under its call, folded until opened; the permission prompts of its
// calls show under the fold's header (#2061 T268, spawnTree.ts). The "Show raw events" toggle opens
// it again with thinking and the CLI's raw lines (#2061 T266). The transcript scrolls in its own view
// and the composer sits below it, so it stays at the bottom of the session pane (2174 FR-027); the
// view follows the newest entry until the user scrolls up, and again after a send (followBottom.ts).
import React, { useEffect, useRef, useState } from "react";
import { ScrollView, View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import { assertNever, type AgentRow, type ContentEntry, type DaemonId, type PermissionMode, type ProjectId, type SessionId, type SessionState } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { FoldToggle } from "../../../ui/FoldToggle";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import { monoFamily } from "../../../platform/fonts";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AvatarMark } from "./AvatarMark";
import { ToolCard } from "./ToolCard";
import { streamRefusalMessage } from "../../../platform/api/errors";
import { Composer } from "./Composer";
import { useFollowBottom } from "./followBottom";
import { PermissionCard } from "./PermissionCard";
import { formatModelId } from "./modelName";
import { Markdown } from "./markdown";
import { SubagentList, TranscriptHeader } from "./TranscriptHeader";
import { groupByRole, withoutEchoedResult } from "./groups";
import { spawnTree, type SpawnRun } from "./spawnTree";
import { AskCard } from "./AskCard";
import { firstCallIds, inputSummary, oneLine, parseQuestions, toolCards, toolName, type ToolCardData, type TranscriptItem } from "./toolCards";
import { runStatus } from "./runStatus";
import { activityOf, usageOf } from "./usage";
import { initialTranscript, onTranscriptEvent, reopenTranscript, type TranscriptState } from "./stream";
import { DocsLink } from "../../../ui/DocsLink";
import { CLAUDE_SETUP_DOCS_URL } from "../../../platform/docs";

const ROLE: Record<ContentEntry["role"], MessageId> = {
  user: "session.role.user",
  assistant: "session.role.assistant",
  system: "session.role.system",
};

/** The small caption of a note: thinking and the CLI's raw lines (the other kinds carry none). */
function noteLabel(kind: ContentEntry["kind"]): MessageId | null {
  switch (kind) {
    case "thinking":
      return "session.entry.thinking";
    case "raw":
      return "session.entry.raw";
    case "text":
    case "tool_call":
    case "tool_result":
    case "status":
    case "model_changed":
    case "model_refused":
      return null;
    default:
      return assertNever(kind);
  }
}

/** A text entry, a status line, or a muted note (thinking, a raw line collapsed behind a toggle). */
function Entry({ entry }: { entry: ContentEntry }) {
  const t = useT();
  const theme = useTheme();
  const [open, setOpen] = useState(false);
  const note = noteLabel(entry.kind);
  const muted = { color: theme.colors.onSurfaceVariant };
  const truncated = entry.truncated ? (
    <Text variant="bodySmall" style={muted}>
      {t("session.content.truncated")}
    </Text>
  ) : null;
  // #1737: a model change and a refused one are one-line markers, as a status line is.
  if (entry.kind === "model_changed" || entry.kind === "model_refused") {
    const line = entry.kind === "model_changed" ? t("model.marker.changed", { model: formatModelId(entry.text) }) : t("model.marker.refused", { model: entry.model ?? "", reason: entry.text });
    return (
      <View testID="transcript-entry" accessible style={{ gap: spacing.xs }}>
        <Text testID={entry.kind === "model_changed" ? "transcript-model-changed" : "transcript-model-refused"} variant="bodySmall" style={{ ...muted, fontStyle: "italic" }} selectable>
          {line}
        </Text>
      </View>
    );
  }
  if (entry.kind === "status") {
    return (
      <View testID="transcript-entry" accessible style={{ gap: spacing.xs }}>
        {entry.text ? (
          <Text variant="bodySmall" style={{ ...muted, fontStyle: "italic" }} selectable>
            {entry.text}
          </Text>
        ) : null}
        {entry.cli_exited ? (
          <Text testID="transcript-cli-exited" variant="bodySmall" style={{ ...muted, fontStyle: "italic" }} selectable>
            {t("transcript.cliExited")}
          </Text>
        ) : null}
        {truncated}
      </View>
    );
  }
  return (
    <View testID="transcript-entry" style={{ gap: spacing.xs }}>
      {note ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <Text variant="labelSmall" style={muted}>
            {t(note)}
          </Text>
          {entry.kind === "raw" ? <FoldToggle open={open} label={t(open ? "transcript.collapse" : "transcript.expand")} onToggle={() => setOpen((o) => !o)} /> : null}
        </View>
      ) : null}
      {entry.kind === "raw" ? (
        open ? (
          <Text variant="bodySmall" selectable style={{ fontFamily: monoFamily }}>
            {entry.text}
          </Text>
        ) : null
      ) : entry.kind === "thinking" ? (
        <Text variant="bodySmall" selectable style={{ ...muted, fontStyle: "italic" }}>
          {entry.text}
        </Text>
      ) : (
        <Markdown source={entry.text} final={entry.role !== "assistant"} />
      )}
      {entry.sign_in_needed ? (
        <>
          <Text testID="transcript-sign-in-needed" variant="bodyMedium" selectable style={{ color: theme.colors.error }}>
            {t("transcript.signInNeeded")}
          </Text>
          <DocsLink url={CLAUDE_SETUP_DOCS_URL} label={t("claude.setupDocs")} testID="transcript-sign-in-docs" />
        </>
      ) : null}
      {truncated}
    </View>
  );
}

/** One tool call and its results as a card; `closed`: the transcript has ended, so a call with no
 * result will not get one. */
function Card({ card, closed }: { card: ToolCardData; closed: boolean }) {
  const t = useT();
  const first = card.calls[0];
  const name = first ? toolName(first.text) : t("session.entry.toolResult");
  const summary = first ? inputSummary(first.text) : oneLine(card.results[0]?.text ?? "");
  const status = card.status === "running" && closed ? "noResult" : card.status;
  // An AskUserQuestion call is the question card, read-only here; answerable it is drawn from its prompt (2487).
  const questions = first ? parseQuestions(first.text) : null;
  if (questions) return <AskCard name={name} questions={questions} status={status} results={card.results.map((r) => r.text)} />;
  return (
    <ToolCard
      name={name}
      summary={summary}
      status={status}
      input={card.calls.map((c) => c.text).join("\n")}
      results={card.results.map((r) => r.text)}
      truncated={[...card.calls, ...card.results].some((e) => e.truncated)}
    />
  );
}

const itemRole = (item: TranscriptItem): ContentEntry["role"] => (item.type === "card" ? "assistant" : item.entry.role);

/** A group of consecutive same-role items: the user's end-aligned in a bubble, the assistant's
 * start-aligned beside one avatar, anything else (status lines) plain. The group carries the role's
 * accessible name (2296 FR-001). */
function Group({ role, children }: { role: ContentEntry["role"]; children: React.ReactNode }) {
  const t = useT();
  const theme = useTheme();
  if (role === "user")
    return (
      <View role="group" accessibilityLabel={t(ROLE.user)} style={{ alignSelf: "flex-end", maxWidth: "85%", gap: spacing.sm, padding: spacing.sm, borderRadius: shape.large, backgroundColor: theme.colors.primaryContainer }}>
        {children}
      </View>
    );
  if (role === "assistant")
    return (
      <View role="group" accessibilityLabel={t(ROLE.assistant)} style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.sm }}>
        <AvatarMark />
        <View style={{ flex: 1, minWidth: 0, gap: spacing.sm }}>{children}</View>
      </View>
    );
  return (
    <View role="group" accessibilityLabel={t(ROLE[role])} style={{ gap: spacing.sm }}>
      {children}
    </View>
  );
}

/** A run's entries under its call, folded until the user opens it. The permission prompts of the
 * calls inside it show under its header, open or folded, so a question is never hidden and a card
 * keeps its state when the run is opened or folded. */
function RunFold({ run, count, cards, children }: { run: SpawnRun | null; count: number; cards: React.ReactNode[]; children: () => React.ReactNode }) {
  const t = useT();
  const theme = useTheme();
  const [open, setOpen] = useState(false);
  if (count === 0) return null;
  const label = open ? t("spawn.hide") : t("spawn.show", { count });
  const state: MessageId = !run ? "spawn.state.finished" : run.running ? "spawn.state.running" : run.end === "error" ? "spawn.state.failed" : run.end === "exited" ? "spawn.state.exited" : "spawn.state.finished";
  const line = t("spawn.group", { type: run?.agentType ?? t("agents.untyped"), count, state: t(state) });
  return (
    <View style={{ gap: spacing.sm }}>
      <View
        testID="spawn-group"
        role="group"
        accessibilityLabel={line}
        style={{ gap: spacing.xs, padding: spacing.sm, borderRadius: shape.small, backgroundColor: theme.colors.surfaceVariant }}
      >
        <Text testID="spawn-group-line" variant="labelMedium" numberOfLines={1} style={{ color: theme.colors.onSurfaceVariant }}>
          {line}
        </Text>
        <FoldToggle open={open} label={label} onToggle={() => setOpen((o) => !o)} />
      </View>
      {cards}
      {open ? <View style={{ gap: spacing.md, marginStart: spacing.md, paddingStart: spacing.sm, borderStartWidth: 1, borderStartColor: theme.colors.outlineVariant }}>{children()}</View> : null}
    </View>
  );
}

/** The run started by call `id`, anywhere in the tree. */
function findRun(runs: readonly SpawnRun[], id: string): SpawnRun | null {
  for (const r of runs) {
    if (r.id === id) return r;
    const inner = findRun(r.children, id);
    if (inner) return inner;
  }
  return null;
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
  /** The session row's model; absent is the CLI's default (#2344 FR-003). */
  model?: string;
  /** The session row's provider id (#1737). */
  provider?: string;
  /** The session row's effort level; absent is the agent's default (#2061 T057). */
  effort?: string;
  /** The session row's permission mode and whether Auto fell back to Default (#2206 FR-009, FR-013). */
  permissionMode?: PermissionMode;
  autoUnavailable?: boolean;
  /** The session row's subagent runs (#2061 T059). */
  agents?: readonly AgentRow[];
  /** The session row's state; the header reads Running only while it is `working` (BUG-2514). */
  sessionState?: SessionState;
  /** The session title, shown in the run header. */
  title?: string;
  /** Little height is left for it: its least height is smaller, so that the composer stays in view. */
  tight?: boolean;
}

const NO_AGENTS: readonly AgentRow[] = [];

/** How many of the newest main-flow entries are drawn, and how many more one press of "Show earlier
 * entries" adds (#2249): drawing the whole history made opening a long transcript take seconds. */
export const ENTRY_PAGE = 200;

/** The transcript's least height above a tall composer, in px. `tight` under other content (the
 * phone's desk, #2989), where it gives up more so that the composer stays in view. */
const TRANSCRIPT_MIN_HEIGHT = 96;
const TRANSCRIPT_MIN_HEIGHT_TIGHT = 40;

export function TranscriptView({ daemon, project, sessionId, model, provider, effort, permissionMode, autoUnavailable, agents = NO_AGENTS, sessionState, title, tight = false }: TranscriptViewProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const [state, setState] = useState<TranscriptState>(initialTranscript);
  const [connected, setConnected] = useState(() => orchestrator.connection.get().kind === "connected");
  const [showRaw, setShowRaw] = useState(false);
  // How many pages of older entries are open, and the seq of the first main-flow entry drawn: the
  // window is anchored to it, so entries streaming in below do not shift its top (#2249).
  const [pages, setPages] = useState(1);
  const anchor = useRef<number | null>(null);
  const bottom = useFollowBottom<React.ComponentRef<typeof ScrollView>>(`${state.entries.at(-1)?.seq ?? 0}:${state.prompts.length}`);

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
      const h = orchestrator.openTranscript({ daemon, project, session: sessionId }, { raw: showRaw });
      handle = h;
      off = h.onEvent((event) => {
        if (handle !== h) return;
        const step = onTranscriptEvent(current, event);
        apply(step.state);
        if (step.reopen) open();
      });
    };
    apply(initialTranscript());
    // The raw toggle renumbers the entries: the window is found again from the newest, as wide as it was.
    anchor.current = null;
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
  }, [orchestrator, daemon, project, sessionId, showRaw]);
  useEffect(() => setPages(1), [daemon, project, sessionId]);

  const notice = NOTICE[state.connection];
  const answerable = connected && state.connection === "live";
  // Each prompt under its tool call; one whose call is not shown (yet) after the entries.
  const card = (h: (typeof state.prompts)[number]) => <PermissionCard key={`prompt-${h.prompt.id}`} daemon={daemon} sessionId={sessionId} held={h} enabled={answerable} />;
  const promptsOf = (toolUseId: string) => state.prompts.filter((h) => h.prompt.tool_use_id === toolUseId);
  const tree = spawnTree(state.entries, state.connection === "closed");
  // A call's prompts go under its first entry only: the agent may repeat a call's block.
  const callId = firstCallIds(state.entries);
  /** The prompts of the calls inside `run`, its nested runs included. */
  const promptsIn = (run: string): typeof state.prompts =>
    tree.entriesOf(run).flatMap((e) => {
      const id = callId(e);
      return id ? [...promptsOf(id), ...(tree.isRun(e) ? promptsIn(id) : [])] : [];
    });
  // A run's prompts are drawn once, under the fold of the run the main flow holds.
  const main = tree.main;
  if (anchor.current === null && main.length > 0) anchor.current = main[Math.max(0, main.length - pages * ENTRY_PAGE)]?.seq ?? null;
  const found = main.findIndex((e) => e.seq === anchor.current);
  const hidden = found < 0 ? Math.max(0, main.length - pages * ENTRY_PAGE) : found;
  const shownMain = hidden > 0 ? main.slice(hidden) : main;
  const showEarlier = () => {
    anchor.current = main[Math.max(0, hidden - ENTRY_PAGE)]?.seq ?? null;
    setPages((p) => p + 1);
  };
  const closed = state.connection === "closed";
  const flow = (list: readonly ContentEntry[], nested: boolean): React.ReactNode =>
    groupByRole(toolCards(withoutEchoedResult(list)), itemRole).map((g) => (
      <Group key={`${showRaw}:${g.items[0] && (g.items[0].type === "card" ? g.items[0].card.seq : g.items[0].entry.seq)}`} role={g.role}>
        {g.items.map((item) => {
          const head = item.type === "card" ? item.card.calls[0] : item.entry;
          const id = head ? callId(head) : null;
          const seq = item.type === "card" ? item.card.seq : item.entry.seq;
          // A pending question prompt is the one card of its call: no second, read-only one; once resolved the call shows read-only (2487).
          const asked = !nested && id !== null && head !== undefined && parseQuestions(head.text) !== null && promptsOf(id).some((h) => h.prompt.ask.kind === "question" && h.resolution === null);
          return (
            <React.Fragment key={`${showRaw}:${seq}`}>
              {item.type === "entry" ? <Entry entry={item.entry} /> : asked ? null : <Card card={item.card} closed={closed} />}
              {id && !nested ? promptsOf(id).map(card) : null}
              {id && head && tree.isRun(head) ? (
                <RunFold run={findRun(tree.roots, id)} count={tree.entriesOf(id).length} cards={nested ? [] : promptsIn(id).map(card)}>
                  {() => flow(tree.entriesOf(id), true)}
                </RunFold>
              ) : null}
            </React.Fragment>
          );
        })}
      </Group>
    ));
  // A prompt whose call is not drawn (older than the window, or not seen yet) shows after the entries.
  const drawn = new Set<string>();
  const markDrawn = (list: readonly ContentEntry[]) => {
    for (const e of list) {
      const id = callId(e);
      if (!id) continue;
      drawn.add(id);
      if (tree.isRun(e)) markDrawn(tree.entriesOf(id));
    }
  };
  markDrawn(shownMain);
  const loose = state.prompts.filter((h) => !h.prompt.tool_use_id || !drawn.has(h.prompt.tool_use_id));
  return (
    <View testID="transcript-view" style={{ flex: 1, minHeight: 0, gap: spacing.md }}>
      <TranscriptHeader
        {...(title ? { title } : {})}
        status={runStatus({ connected, connection: state.connection, pendingPrompts: state.prompts.filter((h) => h.resolution === null).length, working: sessionState === "working" })}
        usage={usageOf(state.entries)}
        activity={activityOf(state.entries)}
        showRaw={showRaw}
        onShowRaw={setShowRaw}
      />
      <View style={{ flex: 1, minHeight: tight ? TRANSCRIPT_MIN_HEIGHT_TIGHT : TRANSCRIPT_MIN_HEIGHT }}>
      <ScrollView
        ref={bottom.ref}
        onScroll={bottom.onScroll}
        scrollEventThrottle={16}
        onContentSizeChange={bottom.onContentSizeChange}
        testID="transcript-scroll"
        focusable role="log" accessibilityLabel={t("transcript.label")} style={{ flex: 1 }} contentContainerStyle={{ gap: spacing.md }}>
        <SubagentList agents={agents} runs={tree.roots} />
        {hidden > 0 ? (
          <Button mode="text" compact testID="transcript-earlier" onPress={showEarlier} style={{ alignSelf: "flex-start" }}>
            {t("transcript.earlier", { count: hidden })}
          </Button>
        ) : null}
        {flow(shownMain, false)}
        {loose.map(card)}
        {state.connection === "live" && state.entries.length === 0 ? <Text>{t("session.content.empty")}</Text> : null}
        {notice ? (
          <View accessible accessibilityRole={state.connection === "opening" ? undefined : "alert"} style={{ gap: spacing.xs }}>
            <Text>{t(notice)}</Text>
            {state.refused ? <Text variant="bodySmall">{t(streamRefusalMessage(state.refused.code, state.refused.reason))}</Text> : null}
          </View>
        ) : null}
      </ScrollView>
      {bottom.away ? (
        <Button mode="contained-tonal" compact testID="transcript-jump" onPress={bottom.follow} style={{ position: "absolute", bottom: spacing.md, alignSelf: "center" }}>
          {bottom.unread ? <Text testID="transcript-jump-unread">{"● "}</Text> : null}
          {bottom.unreadCount > 0 ? t("transcript.jumpNew", { count: bottom.unreadCount }) : t("transcript.jump")}
        </Button>
      ) : null}
      </View>
      {/* Pictures, the command list and alerts can make the composer taller than the pane: it then
          shrinks and scrolls, the transcript keeping its minimum (Review A M1b F3). */}
      <WhenMayChange>
        <ScrollView testID="composer-scroll" style={{ flexGrow: 0, flexShrink: 1 }}>
          <Composer daemon={daemon} sessionId={sessionId} model={model} models={state.models} resolvedModel={state.resolvedModel} provider={provider} effort={effort} permissionMode={permissionMode} autoUnavailable={autoUnavailable} enabled={connected && state.connection !== "closed"} connected={connected} entries={state.entries} onSend={bottom.follow} />
        </ScrollView>
      </WhenMayChange>
    </View>
  );
}
