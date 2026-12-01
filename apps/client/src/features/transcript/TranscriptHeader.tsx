// The transcript header (#2061 T059): the session's token usage and cost, and its subagent runs.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { AgentRow } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { SessionUsage } from "./usage";

export function TranscriptHeader({ usage, agents }: { usage: SessionUsage | null; agents: readonly AgentRow[] }) {
  const t = useT();
  const theme = useTheme();
  const muted = { color: theme.colors.onSurfaceVariant };
  if (!usage && agents.length === 0) return null;
  return (
    <View testID="transcript-header" style={{ gap: spacing.xs }}>
      {usage ? (
        <Text testID="transcript-usage" variant="labelSmall" style={muted}>
          {t("usage.tokens", { input: usage.inputTokens, output: usage.outputTokens })}
          {usage.costUsd !== undefined ? ` · ${t("usage.cost", { cost: usage.costUsd })}` : ""}
        </Text>
      ) : null}
      {agents.length > 0 ? (
        <View accessibilityLabel={t("agents.label")} role="list" style={{ gap: spacing.xs }}>
          <Text variant="labelSmall" style={muted}>
            {t("agents.label")}
          </Text>
          {agents.map((a) => (
            <Text key={a.id} testID="agent-row" role="listitem" variant="bodySmall">
              {t(a.running ? "agents.running" : "agents.stopped", { type: a.agentType ?? t("agents.untyped") })}
            </Text>
          ))}
        </View>
      ) : null}
    </View>
  );
}
