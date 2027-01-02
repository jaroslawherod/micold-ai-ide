// A structured session's live transcript and its prompt composer (#2061 T052, US3 scenario 1). It
// follows the transcript while shown (stream.ts merges), opens again after a reset or a reconnect,
// and says when it is opening, refused, lost or ended. Tool calls and results start collapsed. A
// subagent run's entries show under its call, folded until opened; the permission prompts of its
// calls show under the fold's header (#2061 T268, spawnTree.ts). The "Show raw events" toggle opens
// it again with thinking and the CLI's raw lines (#2061 T266). The transcript scrolls in its own view
// and the composer sits below it, as wide as the pane (#3030 FR-017), so it stays at the bottom of the session
// pane (2174 FR-027); the view follows the newest entry until the user scrolls up, and again after a send (followBottom.ts).
import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import { ActivityIndicator, useTheme } from "react-native-paper";
import { assertNever, type AgentRow, type ConnectionState, type ContentEntry, type DaemonId, type PermissionMode, type ProjectId, type SessionId, type SessionState } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useMayChange } from "../../../platform/api/useMayChange";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { AppBanner, AppButton, AppCard, AppText } from "../../../ui";
import { AppIcon } from "../../../ui/AppIcon";
import { FoldToggle } from "../../../ui/FoldToggle";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import type { AppTheme } from "../../../theme/buildTheme";
import { COMPOSER_COMMAND_MIN, COMPOSER_HEIGHT, COMPOSER_LEAST_HEIGHT, COMPOSER_NOTES_MIN, isWide, QUEUE_FOLDED_HEIGHT, TRANSCRIPT_LOW_HEIGHT, TURN_OVERDUE_HEIGHT, COLUMN_WIDTH } from "../../../theme/layout";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AvatarMark } from "./AvatarMark";
import { ToolCard } from "./ToolCard";
import { streamRefusalMessage } from "../../../platform/api/errors";
import { Composer } from "./Composer";
import { useFollowBottom } from "./followBottom";
import { entryInView, entryMark, holdReadingPlace, keepReadingPlace, readingPlace, type ReadingPlace } from "./readingPlace";
import { PermissionCard } from "./PermissionCard";
import { QueueCard } from "./QueueCard";
import { formatModelId } from "./modelName";
import { Markdown } from "./markdown";
import { nextOpen } from "./opens";
import { useBarPart } from "../../platform/shell/barSlot";
import { RunDetails, SubagentList } from "./TranscriptHeader";
import { saysMore, TurnNotice, useRunningTurn } from "./TurnStrip";
import { groupByRole, withoutEchoedResult } from "./groups";
import { spawnTree, type SpawnRun } from "./spawnTree";
import { AskCard } from "./AskCard";
import { commandRuns } from "./queue";
import { firstCallIds, inputSummary, oneLine, parseQuestions, toolCards, toolName, type ToolCardData, type TranscriptItem } from "./toolCards";
import { RUN_MARK, runStatus } from "./runStatus";
import { activityOf, usageOf } from "./usage";
import { publishEntries, withdrawEntries } from "./followed";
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

/** A quiet one-line marker of the transcript: a status, a model change. */
function Marker({ children, testID }: { children: string; testID?: string }) {
  return (
    <View style={{ maxWidth: COLUMN_WIDTH }}>
      <AppText role="caption" tone="muted" italic selectable {...(testID ? { testID } : {})}>
        {children}
      </AppText>
    </View>
  );
}

/** A text entry, a status line, or a muted note (thinking, a raw line collapsed behind a toggle). */
/** Over the chat while files are dragged over it (#3526). It takes no pointer: the drop reaches the chat under it. */
function DropTarget() {
  const t = useT();
  const theme = useTheme<AppTheme>();
  return (
    <View testID="drop-target" pointerEvents="none" style={{ position: "absolute", top: 0, bottom: 0, start: 0, end: 0, alignItems: "center", justifyContent: "center", gap: spacing.sm, borderWidth: 2, borderStyle: "dashed", borderColor: theme.colors.primary, borderRadius: shape.large, backgroundColor: theme.extraColors.surfaceContainer, opacity: 0.9 }}>
      <AppIcon name="paperclip" size={ICON_SIZE} color={theme.colors.primary} />
      <AppText role="heading">{t("attach.drop")}</AppText>
    </View>
  );
}

/** The pictures a message was sent with, by name (#3520): the history keeps no bytes of them. */
function Attached({ names }: { names: readonly string[] }) {
  const t = useT();
  const { colors } = useTheme();
  return (
    <View testID="transcript-attachments" role="list" accessibilityLabel={t("transcript.attachments")} style={{ flexDirection: "row", flexWrap: "wrap", columnGap: spacing.sm, rowGap: spacing.xs }}>
      {names.map((name, i) => (
        <View key={`${i}-${name}`} role="listitem" style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, maxWidth: "100%" }}>
          <AppIcon name="paperclip" size={ICON_SIZE} color={colors.onSurfaceVariant} />
          <View style={{ flexShrink: 1, minWidth: 0 }}>
            <AppText role="caption" tone="muted" numberOfLines={1}>
              {name}
            </AppText>
          </View>
        </View>
      ))}
    </View>
  );
}

function Entry({ entry }: { entry: ContentEntry }) {
  const t = useT();
  const { colors } = useTheme();
  const [open, setOpen] = useState(false);
  const note = noteLabel(entry.kind);
  const truncated = entry.truncated ? (
    <AppText role="caption" tone="muted">
      {t("session.content.truncated")}
    </AppText>
  ) : null;
  // #1737: a model change and a refused one are one-line markers, as a status line is.
  if (entry.kind === "model_changed" || entry.kind === "model_refused") {
    const line = entry.kind === "model_changed" ? t("model.marker.changed", { model: formatModelId(entry.text) }) : t("model.marker.refused", { model: entry.model ?? "", reason: entry.text });
    return (
      <View testID="transcript-entry" accessible>
        <Marker testID={entry.kind === "model_changed" ? "transcript-model-changed" : "transcript-model-refused"}>{line}</Marker>
      </View>
    );
  }
  // #3001: a turn the user stopped is neither finished nor failed; how its agent ended adds nothing.
  if (entry.interrupted) {
    return (
      <View testID="transcript-entry" accessible style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <AppIcon name="stop-circle-outline" size={ICON_SIZE} color={colors.onSurfaceVariant} />
        <Marker testID="transcript-interrupted">{t("transcript.interrupted")}</Marker>
      </View>
    );
  }
  if (entry.kind === "status") {
    return (
      <View testID="transcript-entry" accessible style={{ gap: spacing.xs }}>
        {entry.text ? <Marker>{entry.text}</Marker> : null}
        {entry.cli_exited ? <Marker testID="transcript-cli-exited">{t("transcript.cliExited")}</Marker> : null}
        {truncated}
      </View>
    );
  }
  return (
    <View testID="transcript-entry" style={{ gap: spacing.xs }}>
      {note ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <AppText role="caption" tone="muted">
            {t(note)}
          </AppText>
          {entry.kind === "raw" ? <FoldToggle open={open} label={t(open ? "transcript.collapse" : "transcript.expand")} onToggle={() => setOpen((o) => !o)} /> : null}
        </View>
      ) : null}
      {entry.kind === "raw" ? (
        open ? (
          <AppText role="code" selectable>
            {entry.text}
          </AppText>
        ) : null
      ) : entry.kind === "thinking" ? (
        <Marker>{entry.text}</Marker>
      ) : (
        <Markdown source={entry.text} final={entry.role !== "assistant"} />
      )}
      {entry.attachments?.length ? <Attached names={entry.attachments} /> : null}
      {entry.sign_in_needed ? (
        // Prose, so at its width (3069 FR-201).
        <View testID="transcript-sign-in" style={{ maxWidth: COLUMN_WIDTH, gap: spacing.xs }}>
          <AppText testID="transcript-sign-in-needed" tone="danger" selectable>
            {t("transcript.signInNeeded")}
          </AppText>
          <DocsLink url={CLAUDE_SETUP_DOCS_URL} label={t("claude.setupDocs")} testID="transcript-sign-in-docs" />
        </View>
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
  const { extraColors } = useTheme<AppTheme>();
  if (role === "user")
    return (
      <View role="group" accessibilityLabel={t(ROLE.user)} style={{ alignSelf: "flex-end", maxWidth: "80%", gap: spacing.sm, paddingVertical: spacing.sm, paddingHorizontal: spacing.md, borderRadius: shape.large, backgroundColor: extraColors.surfaceContainer }}>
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
      <AppCard testID="spawn-group" label={line} padding="sm">
        <AppText testID="spawn-group-line" role="caption" tone="muted" numberOfLines={1}>
          {line}
        </AppText>
        <FoldToggle open={open} label={label} onToggle={() => setOpen((o) => !o)} />
      </AppCard>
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

/** An opening transcript, in the place of its content (R-STATE-2). */
function Opening() {
  const t = useT();
  const { colors } = useTheme();
  return (
    <View accessible style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
      <ActivityIndicator size={ICON_SIZE} color={colors.onSurfaceVariant} />
      <AppText tone="muted">{t("transcript.opening")}</AppText>
    </View>
  );
}

/** A session nothing was sent to (R-STATE-1). Only one who may write is told to. */
function Empty() {
  const t = useT();
  const { colors } = useTheme();
  return (
    <View style={{ flex: 1, justifyContent: "center", alignItems: "center", gap: spacing.sm, paddingVertical: spacing.xl }}>
      <AppIcon name="message-outline" size={EMPTY_ICON_SIZE} color={colors.onSurfaceVariant} />
      <AppText role="heading" align="center">{t("session.content.empty")}</AppText>
      <WhenMayChange>
        <AppText role="caption" tone="muted" align="center">
          {t("session.content.emptyHint")}
        </AppText>
      </WhenMayChange>
    </View>
  );
}

const ICON_SIZE = 16;
const EMPTY_ICON_SIZE = 24;

/** The conversation spans the pane (3069 FR-201); its prose alone keeps the readable width (markdown/blocks.tsx). */
const COLUMN = { width: "100%" } as const;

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
  /** Little height is left for it: its least height is smaller, so that the composer stays in view. */
  tight?: boolean;
  /** The coordinator whose session this is (#3030 FR-006): the composer names it, and its turn's notice does not
   * offer to stop the session (#3001). */
  coordinator?: string;
  /** How much taller the view wants to be, in px, while `tight`: for the turn and the waiting messages (#3001). */
  onWantsHeight?: (height: number) => void;
  /** Whether the open transcript holds no more than its first message, which starts it (#3064); false until it is read. */
  onFresh?: (fresh: boolean) => void;
}

const NO_AGENTS: readonly AgentRow[] = [];

/** How many of the newest main-flow entries are asked for and drawn, and how many more one press of
 * "Show earlier entries" adds (#2249, #3522): all of a long history took seconds to arrive and draw. */
export const ENTRY_PAGE = 200;

/** The transcript's least height above a tall composer, in px. `tight` under other content (the
 * phone's desk, #2989), where it gives up more so that the composer stays in view. */
const TRANSCRIPT_MIN_HEIGHT = 96;
const TRANSCRIPT_MIN_HEIGHT_TIGHT = 40;
/** The view's header and its banner on a phone, as measured. */
const BANNER_HEIGHT = 62;
/** Below these heights a folded queue gives its place to what the composer says, or to a turn that does not stop: both
 * and the composer's row, or the composer and a line, do not fit. */
const QUEUE_AND_NOTE_HEIGHT = QUEUE_FOLDED_HEIGHT + COMPOSER_COMMAND_MIN + COMPOSER_LEAST_HEIGHT + spacing.xs;
const QUEUE_AND_TURN_HEIGHT = QUEUE_FOLDED_HEIGHT + TURN_OVERDUE_HEIGHT + COMPOSER_HEIGHT + TRANSCRIPT_MIN_HEIGHT_TIGHT;

/** The height the jump button needs in the transcript: lower, it would cover what is above it. */
const JUMP_ROOM = 70;

/** Whether the app's own banner says that the connection is lost (ConnectionBanner.tsx): not in a rollout's redial. */
const bannerSays = (c: ConnectionState): boolean => c.kind !== "connected" && !(c.kind === "reconnecting" && c.rollout);

export function TranscriptView({ daemon, project, sessionId, model, provider, effort, permissionMode, autoUnavailable, agents = NO_AGENTS, sessionState, tight = false, coordinator, onWantsHeight, onFresh }: TranscriptViewProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const [state, setState] = useState<TranscriptState>(initialTranscript);
  const [link, setLink] = useState<ConnectionState>(() => orchestrator.connection.get());
  const connected = link.kind === "connected";
  // The heights the parts share (#3030 FR-005), from the view's own, which its parent gives it: nothing here
  // changes it, so what they decide cannot flip back and forth. Undefined until laid out.
  const [height, setHeight] = useState<number | undefined>(undefined);
  const [area, setArea] = useState<number | undefined>(undefined);
  const [notes, setNotes] = useState(false);
  // The turn in progress and the waiting messages (#3001).
  const [opened, setOpened] = useState(0);
  // Files are dropped on and pasted into the whole chat (#3526); while they are over it, it says so.
  const chat = useRef<React.ComponentRef<typeof View>>(null);
  const [dragging, setDragging] = useState(false);
  const composer = useRef<{ focus(): void } | null>(null);
  const focusComposer = () => composer.current?.focus();
  const reopen = useRef(() => {});
  /** Opens again with older entries, once the drawn ones start at the oldest held (#3522). */
  const fetchEarlier = useRef<(tail: number) => void>(() => {});
  const [queueWants, setQueueWants] = useState(0);
  const [queueLeast, setQueueLeast] = useState(0);
  const [queueEditing, setQueueEditing] = useState(false);
  const [noticeHeight, setNoticeHeight] = useState(0);
  const [showRaw, setShowRaw] = useState(false);
  // How many pages of older entries are open, and the seq of the first main-flow entry drawn: the
  // window is anchored to it, so entries streaming in below do not shift its top (#2249).
  const [pages, setPages] = useState(1);
  const anchor = useRef<number | null>(null);
  const latest = state.connection === "opening" ? "" : `${state.entries.at(-1)?.seq ?? 0}:${state.prompts.length}`;
  const bottom = useFollowBottom<React.ComponentRef<typeof ScrollView>>(latest);
  // The reader's place from before the screen was mounted anew (#3046), and what to keep on leaving.
  const place = useRef<ReadingPlace | undefined>(undefined);
  const leaving = useRef({ pages, showRaw, latest, unreadCount: bottom.unreadCount });
  leaving.current = { pages, showRaw, latest, unreadCount: bottom.unreadCount };
  const scrollerNow = () => (bottom.ref.current as unknown as { getScrollableNode?(): HTMLElement } | null)?.getScrollableNode?.();
  // Layout effects: the old transcript's place is kept just before the new one's runs, after its render.
  useLayoutEffect(() => {
    const kept = readingPlace(sessionId);
    place.current = kept;
    if (kept) {
      bottom.holding.current = true;
      bottom.leave(kept.latest, kept.unreadCount);
      setPages(kept.pages);
      setShowRaw(kept.raw);
    }
    return () => {
      // Left before it was put back: the place kept stands.
      if (bottom.holding.current) return;
      const scroller = scrollerNow();
      const at = scroller && !bottom.following.current ? entryInView(scroller) : undefined;
      const { pages, showRaw, latest, unreadCount } = leaving.current;
      keepReadingPlace(sessionId, at && { ...at, from: anchor.current, pages, raw: showRaw, latest, unreadCount });
    };
  }, [sessionId]);
  const live = state.connection !== "opening";
  useEffect(() => {
    const kept = place.current;
    const scroller = scrollerNow();
    if (!live || !kept || !scroller || !bottom.holding.current) return;
    return holdReadingPlace(scroller, kept, () => !bottom.following.current, (found) => {
      bottom.holding.current = false;
      place.current = undefined;
      // The entry is gone: the newest, as a session just opened.
      if (!found && !bottom.following.current) bottom.follow();
    });
  }, [live, showRaw]);

  useEffect(() => {
    let current = initialTranscript();
    let handle: ReturnType<typeof orchestrator.openTranscript> | null = null;
    let off: (() => void) | null = null;
    // The open under way asks for older entries than are held.
    let widening = false;
    const apply = (next: TranscriptState) => {
      current = next;
      setState(next);
    };
    // `from`: the oldest entry that has to be there again, so that a reader keeps their place.
    const open = (from = current.entries[0]?.seq ?? place.current?.from ?? undefined, tail = (place.current?.pages ?? 1) * ENTRY_PAGE) => {
      off?.();
      handle?.close();
      const h = orchestrator.openTranscript({ daemon, project, session: sessionId }, { raw: showRaw, tail, ...(from ? { from } : {}) });
      handle = h;
      off = h.onEvent((event) => {
        if (handle !== h) return;
        const held = current.entries[0]?.seq;
        const step = onTranscriptEvent(current, event);
        if (event.type === "opened" && widening) {
          widening = false;
          // The window takes one more page of what has now arrived.
          const main = spawnTree(step.state.entries).main;
          const at = main.findIndex((e) => e.seq === anchor.current);
          anchor.current = at < 0 ? null : (main[Math.max(0, at - ENTRY_PAGE)]?.seq ?? null);
          setPages((p) => p + 1);
        }
        apply(step.state);
        if (event.type === "opened") setOpened(nextOpen());
        if (step.reopen) open(held);
      });
    };
    apply(initialTranscript());
    // The raw toggle renumbers the entries: the window is found again from the newest, as wide as it was.
    anchor.current = place.current?.from ?? null;
    open();
    fetchEarlier.current = (tail) => {
      if (widening || current.connection !== "live") return;
      widening = true;
      // The state stays as it is: what is shown is replaced when the older entries arrive.
      open(undefined, tail);
    };
    reopen.current = () => {
      widening = false;
      apply(reopenTranscript(current));
      open();
    };
    const offConnection = orchestrator.connection.subscribe((c) => {
      setLink(c);
      // Back from a drop: open again, also after a refusal that a new connection may clear.
      if (c.kind !== "connected" || (current.connection !== "disconnected" && current.connection !== "refused")) return;
      reopen.current();
    });
    return () => {
      offConnection();
      off?.();
      handle?.close();
      handle = null;
    };
  }, [orchestrator, daemon, project, sessionId, showRaw]);
  useEffect(() => setPages(place.current?.pages ?? 1), [daemon, project, sessionId]);
  // What is followed is shared, for a worker's recent actions beside it (#3524).
  useEffect(() => publishEntries(sessionId, state.connection, state.entries), [sessionId, state.connection, state.entries]);
  useEffect(() => () => withdrawEntries(sessionId), [sessionId]);

  const answerable = connected && state.connection === "live";
  const mayChange = useMayChange();
  const phone = !isWide(useWindowDimensions().width);
  const turn = useRunningTurn({ daemon, sessionId, input: state.input, enabled: answerable, focusComposer });
  const noticed = turn !== null && saysMore(turn, mayChange);
  const overdue = turn?.stop === "overdue";
  const handed = (state.input?.handed?.length ?? 0) > 0;
  // A permission request or a question waits for its answer.
  const asked = state.prompts.some((h) => h.resolution === null);
  const waiting = handed || (state.input?.queue.length ?? 0) > 0;
  // A low view: by its height and by what shows, not by what the parts then take.
  const low = height !== undefined && height < TRANSCRIPT_LOW_HEIGHT + (overdue ? TURN_OVERDUE_HEIGHT : waiting ? QUEUE_FOLDED_HEIGHT : 0);
  const wants = queueWants + (tight && overdue ? TURN_OVERDUE_HEIGHT : 0);
  useEffect(() => onWantsHeight?.(wants), [onWantsHeight, wants]);
  const fresh = state.connection === "live" && !state.earlier && state.entries.filter((e) => e.kind === "text" && e.role === "user").length <= 1;
  useEffect(() => {
    onFresh?.(fresh);
    return () => onFresh?.(false);
  }, [onFresh, fresh]);
  // What stops the conversation shows above it (R-STATE-3): the lost connection, or why it was refused.
  // In a low view the app's own banner says the lost connection for both.
  const trouble =
    state.connection === "disconnected"
      ? low && bannerSays(link) ? null : t("transcript.disconnected")
      : state.connection === "refused"
        ? [t("transcript.refused"), state.refused ? t(streamRefusalMessage(state.refused.code, state.refused.reason)) : null].filter((x) => x !== null).join(" ")
        : null;
  // A phone gives the room of its gaps to the queue, the turn and the composer (#3001).
  const gap = low ? spacing.xs : phone ? spacing.sm : spacing.md;
  // What the queue and the turn's notice keep, so that the composer's row with Send stays whole.
  const spare = height === undefined ? Infinity : height - 2 * gap - (mayChange ? COMPOSER_LEAST_HEIGHT : 0);
  const noticeLeast = noticed ? Math.min(noticeHeight, Math.max(0, spare)) : 0;
  const parts = noticeLeast + (noticed ? gap : 0) + queueLeast + (queueLeast > 0 ? gap : 0);
  const room = height === undefined ? undefined : height - gap - parts;
  // A folded queue gives its place to a notice where both do not fit; on the desk always to the turn's (#3001).
  const giveWay = (overdue && (tight || (low && height < QUEUE_AND_TURN_HEIGHT))) || (notes && low && height < QUEUE_AND_NOTE_HEIGHT);
  // The queue's list gives way before the last lines of the conversation do; these only for the composer, and for
  // the form of a waiting message, whose Save would be out of view.
  const lines = low || tight ? TRANSCRIPT_MIN_HEIGHT_TIGHT : TRANSCRIPT_MIN_HEIGHT;
  const left = (room ?? 0) - (trouble ? BANNER_HEIGHT + gap : 0) - COMPOSER_HEIGHT - (notes ? COMPOSER_NOTES_MIN : 0);
  const areaLeast = queueEditing ? 0 : parts > 0 ? Math.max(0, Math.min(lines, left)) : low || notes || trouble ? 0 : lines;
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
  const earlier = state.earlier?.entries ?? 0;
  const showEarlier = () => {
    if (hidden === 0) return fetchEarlier.current(main.length + ENTRY_PAGE);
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
            <View key={`${showRaw}:${seq}`} {...entryMark(seq)}>
              {item.type === "entry" ? <Entry entry={item.entry} /> : asked ? null : <Card card={item.card} closed={closed} />}
              {id && !nested ? promptsOf(id).map(card) : null}
              {id && head && tree.isRun(head) ? (
                <RunFold run={findRun(tree.roots, id)} count={tree.entriesOf(id).length} cards={nested ? [] : promptsIn(id).map(card)}>
                  {() => flow(tree.entriesOf(id), true)}
                </RunFold>
              ) : null}
            </View>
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
  // The run's part of the top bar (3069 FR-006, FR-023): the state, the figures and the details.
  const status = runStatus({ connected, connection: state.connection, pendingPrompts: state.prompts.filter((h) => h.resolution === null).length, working: sessionState === "working" });
  const usage = usageOf(state.entries, state.earlier?.usage);
  const activity = activityOf(state.entries);
  const toolCalls = t("usage.toolCalls", { count: activity.toolCalls + (state.earlier?.tool_calls ?? 0) });
  const cost = usage?.costUsd === undefined ? null : t("usage.cost", { cost: usage.costUsd });
  useBarPart("run", {
    subject: sessionId,
    state: { ...RUN_MARK[status], label: t(`runStatus.${status}`), testID: "status-pill", live: true },
    figures: [cost, toolCalls].filter((x) => x !== null).join(" · "),
    details: (
      <RunDetails
        usage={[usage ? t("usage.tokens", { input: usage.inputTokens, output: usage.outputTokens }) : null, cost, toolCalls, t("usage.subagents", { count: activity.subagents + (state.earlier?.subagents ?? 0) })].filter((x) => x !== null).join(" · ")}
        rawLabel={t("transcript.rawEvents")}
        showRaw={showRaw}
        onShowRaw={setShowRaw}
      />
    ),
  });
  return (
    <View ref={chat} testID="transcript-view" onLayout={(e) => setHeight(e.nativeEvent.layout.height)} style={{ flex: 1, minHeight: 0, gap }}>
      {trouble ? <AppBanner tone="error" text={trouble} testID="transcript-banner" /> : null}
      <View testID="transcript-area" onLayout={(e) => setArea(e.nativeEvent.layout.height)} style={{ flex: 1, minHeight: areaLeast }}>
      <ScrollView
        ref={bottom.ref}
        onScroll={bottom.onScroll}
        scrollEventThrottle={16}
        onContentSizeChange={bottom.onContentSizeChange}
        // The banner above takes height from the view without changing its content: follow then too.
        onLayout={bottom.onContentSizeChange}
        testID="transcript-scroll"
        focusable role="log" accessibilityLabel={t("transcript.label")} style={{ flex: 1 }} contentContainerStyle={{ ...COLUMN, flexGrow: 1, gap: spacing.md }}>
        <SubagentList agents={agents} runs={tree.roots} />
        {hidden + earlier > 0 ? (
          <View style={{ alignSelf: "center" }}>
            <AppButton testID="transcript-earlier" label={t("transcript.earlier", { count: hidden + earlier })} onPress={showEarlier} />
          </View>
        ) : null}
        {flow(shownMain, false)}
        {loose.map(card)}
        {state.connection === "opening" ? <Opening /> : null}
        {state.connection === "live" && state.entries.length === 0 ? <Empty /> : null}
        {closed ? (
          <View accessible accessibilityRole="alert">
            <AppText role="caption" tone="muted">
              {t("transcript.closed")}
            </AppText>
          </View>
        ) : null}
      </ScrollView>
      {bottom.away && (area === undefined || area >= JUMP_ROOM) ? (
        // It floats over the text, so it has the shadow of a thing that floats (R-ELEV-2).
        <View style={{ position: "absolute", bottom: spacing.md, alignSelf: "center" }}>
          <AppCard tone="raised" padding="none">
            <AppButton testID="transcript-jump" icon={bottom.unread ? "circle-medium" : "arrow-down"} {...(bottom.unread ? { iconTestID: "transcript-jump-unread" } : {})} onPress={bottom.follow} label={bottom.unreadCount > 0 ? t("transcript.jumpNew", { count: bottom.unreadCount }) : t("transcript.jump")} />
          </AppCard>
        </View>
      ) : null}
      </View>
      <QueueCard key={sessionId} daemon={daemon} sessionId={sessionId} input={state.input} enabled={answerable} commandRuns={handed && commandRuns(main, asked)} asked={asked} opened={opened} tight={tight || low} low={low && !tight} onEditing={setQueueEditing} giveWay={giveWay} onWantsHeight={setQueueWants} onLeastHeight={setQueueLeast} room={spare - (noticed ? noticeLeast + gap : 0)} focusComposer={focusComposer} reopen={() => reopen.current()} commands={state.commands?.list ?? null} />
      {noticed ? (
        <ScrollView testID="turn-notice" onContentSizeChange={(_, h) => setNoticeHeight(h)} style={{ flexGrow: 0, flexShrink: 0, height: noticeLeast || undefined }}>
          <TurnNotice turn={turn} brief={low || (phone && waiting)} coordinator={coordinator !== undefined} />
        </ScrollView>
      ) : null}
      {/* What the composer says above its box can be taller than the pane: it then scrolls, and the
          transcript gives up its least height for it (#3030 FR-005). The queue's list gives way before it. */}
      <WhenMayChange>
        <Composer daemon={daemon} sessionId={sessionId} model={model} models={state.models} resolvedModel={state.resolvedModel} provider={provider} effort={effort} permissionMode={permissionMode} autoUnavailable={autoUnavailable} enabled={connected && state.connection !== "closed"} connected={connected} entries={state.entries} earlier={state.earlier} onSend={bottom.follow} coordinator={coordinator} onNotes={setNotes} room={room} turn={turn} commands={state.commands?.list ?? null} fieldRef={composer} chat={chat} onDragging={setDragging} />
      </WhenMayChange>
      {dragging ? <DropTarget /> : null}
    </View>
  );
}
