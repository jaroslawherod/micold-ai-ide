// One tool call and its result as a collapsed card (2296 FR-002, FR-009, FR-010): the status icon and
// word, the tool name and a one-line input summary on a header that opens the input and the result in
// monospace. Colours, radii and spacing come from the theme tokens; status is never colour alone.
import React, { useState } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { parseQuestions, type ToolStatus } from "../features/transcript/toolCards";
import { useT } from "../i18n/IntlProvider";
import { monoFamily } from "../platform/fonts";
import { shape, spacing, state } from "../theme/tokens.generated";
import { AppIcon } from "./AppIcon";

export type ToolCardStatus = ToolStatus;

const ICON: Record<ToolCardStatus, string> = {
  running: "progress-clock",
  done: "check-circle-outline",
  failed: "alert-circle-outline",
  noResult: "minus-circle-outline",
};

export interface ToolCardProps {
  name: string;
  summary: string;
  status: ToolCardStatus;
  /** The call's text as written; empty for a result with no call. */
  input: string;
  /** The results' text as written, one block each. */
  results: readonly string[];
  truncated?: boolean;
}

export function ToolCard({ name, summary, status, input, results, truncated }: ToolCardProps) {
  const t = useT();
  const theme = useTheme();
  const [open, setOpen] = useState(false);
  const [focused, setFocused] = useState(false);
  // An AskUserQuestion call reads as its questions and options, not as JSON (2487).
  const questions = parseQuestions(input);
  const asking = questions !== null;
  const word = t(asking && status === "running" ? "toolCard.awaitingAnswer" : asking && status === "noResult" ? "toolCard.noAnswer" : `toolCard.${status}`);
  const colour = status === "failed" ? theme.colors.error : status === "done" ? theme.colors.primary : theme.colors.onSurfaceVariant;
  const mono = { fontFamily: monoFamily, color: theme.colors.onSurface };
  return (
    <View testID="transcript-entry" style={{ borderWidth: 1, borderColor: theme.colors.outlineVariant, borderRadius: shape.medium, backgroundColor: theme.colors.surfaceVariant, overflow: "hidden" }}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={`${name}, ${word}`}
        accessibilityState={{ expanded: open, busy: status === "running" }}
        aria-expanded={open}
        aria-busy={status === "running"}
        onPress={() => setOpen((o) => !o)}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: spacing.sm,
          paddingHorizontal: spacing.sm,
          paddingVertical: spacing.sm,
          borderRadius: shape.medium,
          borderWidth: state.focusRingWidth,
          borderColor: focused ? theme.colors.primary : "transparent",
        }}
      >
        <AppIcon name={ICON[status]} size={18} color={colour} />
        <Text variant="labelLarge" style={{ color: theme.colors.onSurface }}>
          {name}
        </Text>
        <Text variant="bodySmall" numberOfLines={1} style={{ flex: 1, flexShrink: 1, fontFamily: monoFamily, color: theme.colors.onSurfaceVariant }}>
          {summary}
        </Text>
        <Text variant="labelSmall" style={{ color: colour }}>
          {word}
        </Text>
        <AppIcon name={open ? "chevron-up" : "chevron-down"} size={18} color={theme.colors.onSurfaceVariant} />
      </Pressable>
      {open ? (
        <View style={{ gap: spacing.sm, padding: spacing.sm, borderTopWidth: 1, borderTopColor: theme.colors.outlineVariant }}>
          {asking
            ? questions.map((q, i) => (
                <View key={i} style={{ gap: spacing.xs }}>
                  {q.header ? (
                    <Text variant="labelMedium" style={{ color: theme.colors.onSurfaceVariant }}>
                      {q.header}
                    </Text>
                  ) : null}
                  <Text variant="bodyMedium" selectable style={{ color: theme.colors.onSurface }}>
                    {q.question}
                  </Text>
                  {q.options.map((o, j) => (
                    <Text key={j} variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
                      <Text variant="labelLarge" style={{ color: theme.colors.onSurface }}>
                        {o.label}
                      </Text>
                      {o.description ? ` - ${o.description}` : ""}
                    </Text>
                  ))}
                </View>
              ))
            : input ? (
                <Text variant="bodySmall" selectable style={mono}>
                  {input}
                </Text>
              ) : null}
          {results.length === 0 && input && !(asking && status === "running") ? (
            <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
              {t(status === "noResult" ? (asking ? "toolCard.noAnswer" : "toolCard.noResult") : "toolCard.noResultYet")}
            </Text>
          ) : null}
          {results.map((text, i) => (
            <Text key={i} variant="bodySmall" selectable style={mono}>
              {text}
            </Text>
          ))}
          {truncated ? (
            <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
              {t("session.content.truncated")}
            </Text>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}
