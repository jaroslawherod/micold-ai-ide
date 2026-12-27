// The Overview (2174 US1, FR-004): a triage board. Counts per group on top, then the groups in the
// order needs you, errors, working, idle, each a header and its worktree cards. Headers and cards
// share one wrapping container, keyed, so a card that changes group moves without remounting and its
// focused line keeps focus. Card widths follow the column rule (FR-012, research R13).
import React, { useState } from "react";
import { Pressable, View, type LayoutChangeEvent } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { LocationId, SessionId } from "@micold/protocol";
import { OverviewCard } from "./OverviewCard";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { CARD_GAP, gridColumns } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { needsYouQuestions } from "../../coordination/child";
import { projectLabel } from "../../coordination/coordinatorCauseKey";
import { openCoordinator } from "../../coordination/desk/address";
import { Notice } from "../sidebar/Sidebar";
import { parallelCount } from "../../coordination/runs/runs";
import { questionTitle } from "../../coordination/workerTuning";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import type { LocationRowModel } from "../sidebar/store";
import { TRIAGE_ORDER, triage, type TriageGroup } from "./triage";

const GROUP: Record<TriageGroup, { title: MessageId; count: MessageId }> = {
  "needs-you": {
    title: "overview.group.needsYou",
    count: "overview.count.needsYou",
  },
  errors: { title: "overview.group.errors", count: "overview.count.errors" },
  working: { title: "overview.group.working", count: "overview.count.working" },
  idle: { title: "overview.group.idle", count: "overview.count.idle" },
};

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
  return (
    <View style={{ gap: spacing.sm }}>
      <Text variant="titleLarge" accessibilityRole="header">
        {t("overview.title")}
      </Text>
      {board ? (
        <View
          testID="triage-counts"
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            columnGap: spacing.lg,
          }}
        >
          {TRIAGE_ORDER.map((g) => (
            <Text
              key={g}
              variant="labelLarge"
              style={{ color: theme.colors.onSurfaceVariant }}
            >
              {t(GROUP[g].count, { count: board.counts[g] })}
            </Text>
          ))}
        </View>
      ) : null}
      {board && board.offline > 0 ? (
        <Text
          testID="triage-offline"
          variant="bodySmall"
          style={{ color: theme.colors.onSurfaceVariant }}
        >
          {t("overview.offline", { count: board.offline })}
        </Text>
      ) : null}
      {empty ? (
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
      <QuestionsGroup />
      <View
        testID="overview-grid"
        onLayout={(e: LayoutChangeEvent) =>
          setMeasured(e.nativeEvent.layout.width)
        }
        style={{ flexDirection: "row", flexWrap: "wrap", gap: CARD_GAP }}
      >
        {board?.groups.flatMap((group) => [
          <View
            key={`group-${group.id}`}
            testID={`triage-group-${group.id}`}
            style={{ width: "100%" }}
          >
            <Text variant="titleMedium" accessibilityRole="header">
              {t(GROUP[group.id].title)}
            </Text>
          </View>,
          ...group.cards.map((card) => (
            <OverviewCard
              key={card.row.key}
              row={card.row}
              stale={card.stale}
              sessions={card.sessions}
              width={cardWidth}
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
