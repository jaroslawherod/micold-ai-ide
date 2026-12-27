// One tool call and its result as a card (2296 FR-002, FR-009, FR-010): the status icon and word, the
// tool name and a one-line input summary on a header that opens the input and the result in monospace.
// It starts folded, a failed one open (#2381 M5.3, R-TCARD-1): the failure is what the reader needs.
// Colours, radii and spacing come from the kit and the theme tokens; status is never colour alone.
import React, { useState } from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import type { ToolStatus } from "./toolCards";
import { useT } from "../../../i18n/IntlProvider";
import type { AppTheme } from "../../../theme/buildTheme";
import { shape, spacing, state } from "../../../theme/tokens.generated";
import { AppCard, AppPill, AppText } from "../../../ui";
import { AppIcon } from "../../../ui/AppIcon";
import { FoldChevron } from "../../../ui/FoldChevron";

export type ToolCardStatus = ToolStatus;

const ICON: Record<ToolCardStatus, string> = {
  running: "progress-clock",
  done: "check-circle-outline",
  failed: "alert-circle-outline",
  noResult: "minus-circle-outline",
};
const ICON_SIZE = 16;
/** The header is the touch target (R-DENS-1). */
const HEADER_HEIGHT = 40;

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
  const { colors, extraColors } = useTheme<AppTheme>();
  // The reader's own choice, once made, stands whatever the call's status becomes.
  const [chosen, setChosen] = useState<boolean | null>(null);
  const open = chosen ?? status === "failed";
  const [focused, setFocused] = useState(false);
  const word = t(`toolCard.${status}`);
  const colour = status === "failed" ? colors.error : status === "done" ? extraColors.success : colors.onSurfaceVariant;
  return (
    <AppCard testID="transcript-entry" padding="none" {...(status === "failed" ? { status: "error" as const } : {})}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={`${name}, ${word}`}
        accessibilityState={{ expanded: open, busy: status === "running" }}
        aria-expanded={open}
        aria-busy={status === "running"}
        onPress={() => setChosen(!open)}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: spacing.sm,
          paddingHorizontal: spacing.sm,
          minHeight: HEADER_HEIGHT,
          borderRadius: shape.medium,
          borderWidth: state.focusRingWidth,
          borderColor: focused ? colors.primary : "transparent",
        }}
      >
        <FoldChevron open={open} color={colors.onSurfaceVariant} />
        <AppIcon name={ICON[status]} size={ICON_SIZE} color={colour} />
        <AppText role="label">{name}</AppText>
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="code" tone="muted" numberOfLines={1}>
            {summary}
          </AppText>
        </View>
        {status === "failed" ? (
          <AppPill tone="error" label={word} />
        ) : (
          <AppText role="labelMedium" tone="muted">
            {word}
          </AppText>
        )}
      </Pressable>
      {open ? (
        <View style={{ gap: spacing.sm, padding: spacing.md, borderTopWidth: 1, borderTopColor: colors.outlineVariant, backgroundColor: extraColors.surfaceContainer }}>
          {input ? (
            <AppText role="code" selectable>
              {input}
            </AppText>
          ) : null}
          {results.length === 0 && input ? (
            <AppText role="caption" tone="muted">
              {t(status === "noResult" ? "toolCard.noResult" : "toolCard.noResultYet")}
            </AppText>
          ) : null}
          {results.map((text, i) => (
            <AppText key={i} role="code" selectable>
              {text}
            </AppText>
          ))}
          {truncated ? (
            <AppText role="caption" tone="muted">
              {t("session.content.truncated")}
            </AppText>
          ) : null}
        </View>
      ) : null}
    </AppCard>
  );
}
