// The transcript header (#2061 T059): the session's token usage and cost, and its subagent runs:
// the spawn tree from the transcript when it holds any (T268), else the hooks' flat rows.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { AgentRow } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { SpawnRun } from "./spawnTree";
import type { SessionUsage } from "./usage";

/** The runs in tree order, each with its depth. */
function flatten(runs: readonly SpawnRun[], depth = 0): { run: SpawnRun; depth: number }[] {
  return runs.flatMap((run) => [{ run, depth }, ...flatten(run.children, depth + 1)]);
}

export function TranscriptHeader({ usage, agents, runs = [] }: { usage: SessionUsage | null; agents: readonly AgentRow[]; runs?: readonly SpawnRun[] }) {
  const t = useT();
  const theme = useTheme();
  const muted = { color: theme.colors.onSurfaceVariant };
  if (!usage && agents.length === 0 && runs.length === 0) return null;
  const state = (running: boolean, type: string | null | undefined, end: SpawnRun["end"] = null) =>
    t(end === "error" ? "spawn.error" : end === "exited" ? "spawn.exited" : running ? "agents.running" : "agents.stopped", { type: type ?? t("agents.untyped") });
  return (
    <View testID="transcript-header" style={{ gap: spacing.xs }}>
      {usage ? (
        <Text testID="transcript-usage" variant="labelSmall" style={muted}>
          {t("usage.tokens", { input: usage.inputTokens, output: usage.outputTokens })}
          {usage.costUsd !== undefined ? ` · ${t("usage.cost", { cost: usage.costUsd })}` : ""}
        </Text>
      ) : null}
      {runs.length > 0 || agents.length > 0 ? (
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
      ) : null}
    </View>
  );
}
