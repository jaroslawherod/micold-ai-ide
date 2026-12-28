// The Overview (2174 US1, FR-004): a triage board. Its title and the filters, each with its count, are
// the top bar's (3069 FR-004); then the groups in the
// order needs you, errors, working, idle, each a header and its worktree cards. Headers and cards
// share one container, keyed, so a card that changes group moves without remounting and its focused
// line keeps focus. Card widths follow the column rule (FR-012, research R13). Once every height is
// known they are packed, each as tall as its content (3069 FR-206, `masonry`); until then they wrap.
// Once packed they stay so: what is not measured yet is placed at an estimate of its height.
import React, { useState } from "react";
import { Pressable, View, type LayoutChangeEvent, type ViewStyle } from "react-native";
import { masonry } from "./masonry";
import { Button, Text, useTheme } from "react-native-paper";
import type { LocationId, SessionId } from "@micold/protocol";
import { estimatedCardHeight, OverviewCard } from "./OverviewCard";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { CARD_GAP, gridColumns } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { needsYouQuestions } from "../../coordination/child";
import { projectLabel } from "../../coordination/coordinatorCauseKey";
import { openCoordinator } from "../../coordination/desk/address";
import { useNoDaemon } from "../../fleet/noDaemon";
import { NoDaemonNotice } from "../../fleet/NoDaemonNotice";
import { Notice } from "../sidebar/Sidebar";
import { parallelCount } from "../../coordination/runs/runs";
import { questionTitle } from "../../coordination/workerTuning";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import type { LocationRowModel } from "../sidebar/store";
import { useBarPart } from "../shell/barSlot";
import { useSessionFilter } from "../sidebar/sidebarState";
import { EmptyState } from "../../../ui";
import { filterTriage, SESSION_FILTERS, sessionTotal, triage, type SessionFilter, type TriageGroup } from "./triage";

const GROUP: Record<TriageGroup, MessageId> = {
  "needs-you": "overview.group.needsYou",
  errors: "overview.group.errors",
  working: "overview.group.working",
  idle: "overview.group.idle",
};
/** A group header's height before it is measured. */
const HEADER_ESTIMATE = 24;
const FILTER: Record<SessionFilter, MessageId> = { all: "overview.filter.all", ...GROUP };

export interface OverviewProps {
  wide: boolean;
  estimatedWidth: number;
  /** The session open in view: never counted as needing the user. */
  open?: SessionId;
  onOpenSession?: (id: SessionId) => void;
  onOpenChanges?: (row: LocationRowModel) => void;
  /** Opens a worktree's Runs screen from its card's count (#1956 FR-007). */
  onOpenRuns?: (id: LocationId) => void;
  onAddProject?: () => void;
  onNewSession?: () => void;
}

export function Overview({
  wide,
  estimatedWidth,
  open,
  onOpenSession,
  onOpenChanges,
  onOpenRuns,
  onAddProject,
  onNewSession,
}: OverviewProps) {
  const t = useT();
  const theme = useTheme();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const [measured, setMeasured] = useState<number | null>(null);
  const width = Math.max(0, measured ?? estimatedWidth);
  const columns = gridColumns(width, wide);
  // Floored: a fractional width can round up past the row and wrap its last card.
  const cardWidth = Math.floor(
    columns === 1 ? width : (width - CARD_GAP * (columns - 1)) / columns,
  );
  const board = snapshot ? triage(snapshot, connection, open) : undefined;
  const empty = board !== undefined && board.groups.length === 0;
  // With nothing to show, why there is no daemon to work with comes before what could be added to it (#3074).
  const noDaemon = useNoDaemon();
  const { filter, pick } = useSessionFilter();
  const shown = board ? filterTriage(board, filter, open) : undefined;
  // Coordinators' questions are listed under All and Needs you, and counted in neither.
  const asks = filter === "all" || filter === "needs-you";
  const questions = needsYouQuestions(snapshot);
  // No count before the first snapshot: never a 0 that is not one (R-STATE-2).
  const count = (f: SessionFilter) => (board ? { count: f === "all" ? sessionTotal(board) : board.counts[f] } : {});
  const options = SESSION_FILTERS.map((f) => ({ id: f, label: t(FILTER[f]), testID: `session-filter-${f}`, ...count(f) }));
  const chosen = options.find((o) => o.id === filter)!;
  useBarPart("screen", {
    identity: { title: t("desk.allSessions.title"), titleTestID: "sessions-title" },
    views: {
      kind: "filters",
      value: filter,
      options,
      onChange: (id) => pick(id as SessionFilter),
      collapsedLabel: t("overview.filter.chosen", { name: chosen.count === undefined ? chosen.label : `${chosen.label} ${chosen.count}` }),
    },
  });
  // What the grid holds, in board order: the measured heights decide where each one goes.
  const [heights, setHeights] = useState<Record<string, number>>({});
  const items = (shown?.groups ?? []).flatMap((group) => [
    { key: `group-${group.id}`, full: true, estimate: HEADER_ESTIMATE },
    ...group.cards.map((card) => ({ key: card.row.key, full: false, estimate: estimatedCardHeight(card.sessions.length) })),
  ]);
  const known = items.every((i) => heights[i.key] !== undefined);
  const [wasPacked, setWasPacked] = useState(false);
  if (known && items.length > 0 && !wasPacked) setWasPacked(true);
  const packed = known || wasPacked ? masonry(items.map((i) => ({ height: heights[i.key] ?? i.estimate, full: i.full })), columns, CARD_GAP) : undefined;
  const places = new Map<string, ViewStyle>(packed?.spots.map((spot, at) => [items[at]!.key, { position: "absolute", top: spot.top, start: spot.column * (cardWidth + CARD_GAP) }]));
  const measure = (key: string) => (e: LayoutChangeEvent) => {
    const height = e.nativeEvent.layout.height;
    setHeights((held) => (held[key] === height ? held : { ...held, [key]: height }));
  };
  const nothing = filter !== "all" && shown !== undefined && shown.groups.length === 0 && !(asks && questions.length > 0);
  return (
    <View style={{ gap: spacing.sm }}>
      {board && board.offline > 0 ? (
        <Text
          testID="triage-offline"
          variant="bodySmall"
          style={{ color: theme.colors.onSurfaceVariant }}
        >
          {t("overview.offline", { count: board.offline })}
        </Text>
      ) : null}
      {empty && noDaemon ? <NoDaemonNotice t={t} state={noDaemon} /> : null}
      {empty && !noDaemon ? (
        <View style={{ gap: spacing.sm, alignItems: "flex-start" }}>
          <Notice
            id={
              snapshot?.locations.length === 0
                ? "overview.empty"
                : "overview.noSessions"
            }
          />
          <WhenMayChange>
            <View
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                gap: spacing.sm,
              }}
            >
              <Button
                mode="contained-tonal"
                onPress={onNewSession}
                accessibilityLabel={t("session.new.action")}
              >
                {t("session.new.action")}
              </Button>
              <Button
                mode="outlined"
                onPress={onAddProject}
                accessibilityLabel={t("project.add.action")}
              >
                {t("project.add.action")}
              </Button>
            </View>
          </WhenMayChange>
        </View>
      ) : null}
      {asks ? <QuestionsGroup /> : null}
      {nothing && !empty ? <EmptyState testID="filter-empty" icon="filter-off-outline" title={t("overview.filter.empty")} text={t("overview.filter.emptyHint")} /> : null}
      <View
        testID="overview-grid"
        onLayout={(e: LayoutChangeEvent) =>
          setMeasured(e.nativeEvent.layout.width)
        }
        style={packed ? { height: packed.height } : { flexDirection: "row", flexWrap: "wrap", alignItems: "flex-start", gap: CARD_GAP }}
      >
        {shown?.groups.flatMap((group) => [
          <View
            key={`group-${group.id}`}
            testID={`triage-group-${group.id}`}
            onLayout={measure(`group-${group.id}`)}
            style={[{ width: "100%" }, places.get(`group-${group.id}`)]}
          >
            <Text variant="titleMedium" accessibilityRole="header">
              {t(GROUP[group.id])}
            </Text>
          </View>,
          ...group.cards.map((card) => (
            <OverviewCard
              key={card.row.key}
              row={card.row}
              stale={card.stale}
              sessions={card.sessions}
              width={cardWidth}
              place={places.get(card.row.key)}
              onLayout={measure(card.row.key)}
              onOpenSession={onOpenSession}
              onOpenChanges={onOpenChanges}
              runCount={
                snapshot ? parallelCount(snapshot, card.row.location.id) : 0
              }
              onOpenRuns={onOpenRuns}
            />
          )),
        ])}
      </View>
    </View>
  );
}

/** The coordinators' questions waiting for the user (#2778 M4, US6 s2, US9 s1): one line each, opening its coordinator. */
function QuestionsGroup() {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const questions = needsYouQuestions(snapshot);
  if (questions.length === 0) return null;
  return (
    <View testID="triage-group-questions" style={{ gap: spacing.xs }}>
      <Text variant="titleMedium" accessibilityRole="header">
        {t("overview.group.questions")}
      </Text>
      {questions.map((q) => (
        <Pressable
          key={q.request_id}
          testID="overview-question"
          accessibilityRole="link"
          onPress={() => openCoordinator(q.coordinator)}
        >
          <Text variant="bodyMedium">
            {t("overview.question", {
              coordinator:
                snapshot?.coordinators?.find((c) => c.id === q.coordinator)
                  ?.name ?? "",
              subject: questionTitle(t, q, (identity) => projectLabel(identity, snapshot?.projects)),
            })}
          </Text>
        </Pressable>
      ))}
    </View>
  );
}
