// The run header (2296 FR-004, FR-006): title, status pill, usage figures and the Raw events switch, kept
// in view above the scrolling transcript. SubagentList is the subagent runs (#2061 T059): the spawn tree
// from the transcript when it holds any (T268), else the hooks' flat rows.
import React from "react";
import { View } from "react-native";
import { Switch, Text, useTheme } from "react-native-paper";
import type { AgentRow } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { SpawnRun } from "./spawnTree";
import { StatusPill } from "../../components/StatusPill";
import type { RunStatus } from "./runStatus";
import type { SessionActivity, SessionUsage } from "./usage";

/** The runs in tree order, each with its depth. */
function flatten(runs: readonly SpawnRun[], depth = 0): { run: SpawnRun; depth: number }[] {
  return runs.flatMap((run) => [{ run, depth }, ...flatten(run.children, depth + 1)]);
}

export function TranscriptHeader({ title, status, usage, activity, showRaw, onShowRaw }: { title?: string; status: RunStatus; usage: SessionUsage | null; activity: SessionActivity; showRaw: boolean; onShowRaw: (on: boolean) => void }) {
  const t = useT();
  const theme = useTheme();
  const muted = { color: theme.colors.onSurfaceVariant };
  return (
    <View testID="transcript-header" style={{ gap: spacing.xs, paddingBottom: spacing.sm, borderBottomWidth: 1, borderBottomColor: theme.colors.outlineVariant }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        {title ? (
          <Text testID="transcript-title" variant="titleSmall" numberOfLines={1} style={{ flexShrink: 1, minWidth: 0 }}>
            {title}
          </Text>
        ) : null}
        <StatusPill status={status} />
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, marginStart: "auto" }}>
          <Switch value={showRaw} onValueChange={onShowRaw} accessibilityLabel={t("transcript.rawEvents")} />
          <Text variant="labelSmall">{t("transcript.rawEvents")}</Text>
        </View>
      </View>
      <Text testID="transcript-usage" variant="labelSmall" style={muted}>
        {[
          usage ? t("usage.tokens", { input: usage.inputTokens, output: usage.outputTokens }) : null,
          usage?.costUsd !== undefined ? t("usage.cost", { cost: usage.costUsd }) : null,
          t("usage.toolCalls", { count: activity.toolCalls }),
          t("usage.subagents", { count: activity.subagents }),
        ]
          .filter((x) => x !== null)
          .join(" · ")}
      </Text>
    </View>
  );
}

export function SubagentList({ agents, runs = [] }: { agents: readonly AgentRow[]; runs?: readonly SpawnRun[] }) {
  const t = useT();
  const theme = useTheme();
  const muted = { color: theme.colors.onSurfaceVariant };
  if (agents.length === 0 && runs.length === 0) return null;
  const state = (running: boolean, type: string | null | undefined, end: SpawnRun["end"] = null) =>
    t(end === "error" ? "spawn.error" : end === "exited" ? "spawn.exited" : running ? "agents.running" : "agents.stopped", { type: type ?? t("agents.untyped") });
  return (
    <View testID="subagent-list" style={{ gap: spacing.xs }}>
        <View accessibilityLabel={t("agents.label")} role="list" style={{ gap: spacing.xs }}>
          <Text variant="labelSmall" style={muted}>
            {t("agents.label")}
          </Text>
          {runs.length > 0
            ? flatten(runs).map(({ run, depth }) => {
                const label = run.description ? t("agents.described", { run: state(run.running, run.agentType, run.end), description: run.description }) : state(run.running, run.agentType, run.end);
                return (
                  <Text key={run.id} testID="spawn-run" role="listitem" accessibilityLabel={label} variant="bodySmall" style={{ marginStart: depth * spacing.md }}>
                    {label}
                  </Text>
                );
              })
            : agents.map((a) => (
                <Text key={a.id} testID="agent-row" role="listitem" variant="bodySmall">
                  {state(a.running, a.agentType)}
                </Text>
              ))}
        </View>
    </View>
  );
}
