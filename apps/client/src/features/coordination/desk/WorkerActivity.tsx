// A worker's steps and its recent actions (#3524): in the desk's right column, or over its session where there
// is no column. The actions are the tool calls of the transcript the desk already follows.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { ChildRow, ContentEntry } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useIsRtl } from "../../../platform/direction";
import { spacing } from "../../../theme/tokens.generated";
import { AppListRow, AppText, CutText, StateMark, type StateTone } from "../../../ui";
import { AppIcon } from "../../../ui/AppIcon";
import { AppLoading } from "../../../ui/AppLoading";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { useFollowed } from "../../sessions/transcript/followed";
import { inputSummary, toolCards, toolName, type ToolCardData, type ToolStatus } from "../../sessions/transcript/toolCards";
import { TaskStepsList } from "../TaskSteps";
import { Section } from "./Section";

/** How many of the newest actions are listed. */
export const RECENT_ACTIONS = 15;

const STATUS: Record<ToolStatus, { glyph: string; tone: StateTone }> = {
  running: { glyph: "◌", tone: "muted" },
  done: { glyph: "✓", tone: "success" },
  failed: { glyph: "✕", tone: "error" },
  noResult: { glyph: "–", tone: "muted" },
};

/** The main agent's newest tool calls, newest first; a subagent's calls are its run's. */
export function recentActions(entries: readonly ContentEntry[]): ToolCardData[] {
  return toolCards(entries.filter((e) => !e.parent_tool_use_id))
    .flatMap((item) => (item.type === "card" && item.card.calls.length > 0 ? [item.card] : []))
    .slice(-RECENT_ACTIONS)
    .reverse();
}

export function WorkerActivity({ worker }: { worker: ChildRow }) {
  const t = useT();
  const task = useSnapshot((s) => s.snapshot?.tasks?.find((x) => x.unit === worker.unit)?.id);
  return (
    <>
      <Section title={t("desk.activity.steps")} testID="desk-steps">
        {task ? (
          <TaskStepsList key={task} task={task} />
        ) : (
          <AppText tone="muted" testID="desk-steps-none">
            {t("desk.activity.noSteps")}
          </AppText>
        )}
      </Section>
      <Section title={t("desk.activity.actions")} testID="desk-actions">
        <Actions session={worker.session ?? undefined} />
      </Section>
    </>
  );
}

function Actions({ session }: { session: string | undefined }) {
  const t = useT();
  const terminal = useSnapshot((s) => s.snapshot?.sessions.find((x) => x.id === session)?.kind === "terminal");
  const followed = useFollowed((s) => (session ? s.bySession[session] : undefined));
  const actions = recentActions(followed?.entries ?? []);
  if (actions.length === 0) {
    if (followed?.connection === "opening") return <AppLoading testID="desk-actions-loading" label={t("desk.activity.loading")} />;
    const why = terminal ? "desk.activity.terminal" : session && followed?.connection !== "live" ? "desk.activity.unread" : "desk.activity.none";
    return (
      <AppText tone="muted" testID="desk-actions-empty">
        {t(why)}
      </AppText>
    );
  }
  return (
    <>
      {actions.map((card) => {
        const text = card.calls[0]!.text;
        const summary = inputSummary(text);
        return (
          <View key={card.seq} testID={`desk-action-${card.seq}`} style={{ gap: spacing.xs }}>
            <View style={{ flexDirection: "row", justifyContent: "space-between", gap: spacing.sm }}>
              <View style={{ flex: 1, minWidth: 0 }}>
                <CutText>{toolName(text)}</CutText>
              </View>
              <StateMark {...STATUS[card.status]} label={t(`toolCard.${card.status}`)} />
            </View>
            {summary ? (
              <CutText role="code" tone="muted">
                {summary}
              </CutText>
            ) : null}
          </View>
        );
      })}
    </>
  );
}

/** Where there is no column: one row over the worker's session that says where it stands and opens both. */
export function WorkerActivityRow({ worker, onOpen }: { worker: ChildRow; onOpen(): void }) {
  const t = useT();
  const { colors } = useTheme();
  const rtl = useIsRtl();
  const at = useSnapshot((s) => s.snapshot?.tasks?.find((x) => x.unit === worker.unit)?.steps?.standing);
  const title = t("desk.activity.title");
  const subtitle = at ? `${at.action} · ${at.name}` : undefined;
  return (
    <View style={{ paddingHorizontal: spacing.sm }}>
      <AppListRow
        testID="desk-activity-row"
        title={title}
        {...(subtitle ? { subtitle } : {})}
        accessibilityLabel={subtitle ? `${title}, ${subtitle}` : title}
        trailing={<AppIcon name={rtl ? "chevron-left" : "chevron-right"} size={20} color={colors.onSurfaceVariant} />}
        onPress={onOpen}
      />
    </View>
  );
}
