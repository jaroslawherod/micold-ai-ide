// What a run says of itself (2296 FR-004, FR-006): RunDetails in the top bar's details panel; SubagentList is the subagent runs (#2061 T059): the spawn tree
// from the transcript when it holds any (T268), else the hooks' flat rows.
import React from "react";
import { View } from "react-native";
import { Switch } from "react-native-paper";
import type { AgentRow } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui";
import type { SpawnRun } from "./spawnTree";

/** The runs in tree order, each with its depth. */
function flatten(runs: readonly SpawnRun[], depth = 0): { run: SpawnRun; depth: number }[] {
  return runs.flatMap((run) => [{ run, depth }, ...flatten(run.children, depth + 1)]);
}

/** The shown run's figures and the Raw events switch, in the top bar's details panel (3069 FR-006).
 * Plain props: the panel renders in a portal, outside the translator. */
export function RunDetails({ usage, rawLabel, showRaw, onShowRaw }: { usage: string; rawLabel: string; showRaw: boolean; onShowRaw: (on: boolean) => void }) {
  return (
    <View testID="run-details" style={{ gap: spacing.xs }}>
      <AppText testID="transcript-usage" role="caption" tone="muted">
        {usage}
      </AppText>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <Switch value={showRaw} onValueChange={onShowRaw} accessibilityLabel={rawLabel} />
        <AppText role="caption">{rawLabel}</AppText>
      </View>
    </View>
  );
}

export function SubagentList({ agents, runs = [] }: { agents: readonly AgentRow[]; runs?: readonly SpawnRun[] }) {
  const t = useT();
  if (agents.length === 0 && runs.length === 0) return null;
  const state = (running: boolean, type: string | null | undefined, end: SpawnRun["end"] = null) =>
    t(end === "error" ? "spawn.error" : end === "exited" ? "spawn.exited" : running ? "agents.running" : "agents.stopped", { type: type ?? t("agents.untyped") });
  return (
    <View testID="subagent-list" accessibilityLabel={t("agents.label")} role="list" style={{ gap: spacing.xs }}>
      <AppText role="caption" tone="muted">
        {t("agents.label")}
      </AppText>
      {runs.length > 0
        ? flatten(runs).map(({ run, depth }) => {
            const label = run.description ? t("agents.described", { run: state(run.running, run.agentType, run.end), description: run.description }) : state(run.running, run.agentType, run.end);
            return (
              <View key={run.id} testID="spawn-run" role="listitem" accessibilityLabel={label} style={{ marginStart: depth * spacing.md }}>
                <AppText role="caption">{label}</AppText>
              </View>
            );
          })
        : agents.map((a) => (
            <View key={a.id} testID="agent-row" role="listitem">
              <AppText role="caption">{state(a.running, a.agentType)}</AppText>
            </View>
          ))}
    </View>
  );
}
