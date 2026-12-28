// One column of a board (#2814 FR-050): its name, `n/limit`, how many items are paused beside it, a
// full or over-full mark as an icon with words, and its cards or an empty line. A foldable column
// starts folded.
import React, { useState, type ReactNode } from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useT } from "../../i18n/IntlProvider";
import { BOARD_COLUMN_MIN_WIDTH } from "../../theme/layout";
import { shape, spacing } from "../../theme/tokens.generated";
import { AppIcon } from "../../ui/AppIcon";
import { FoldToggle } from "../../ui/FoldToggle";

export interface BoardColumnProps {
  title: string;
  /** The region's accessible name: the title with the board it is on. */
  label: string;
  count: number;
  limit?: number;
  paused: number;
  /** The items on hold (#2956). */
  onHold?: number;
  mark?: "full" | "over";
  foldable?: boolean;
  /** Fills the width given to it (a phone) instead of an equal share of its row. */
  wide?: boolean;
  testID: string;
  children?: ReactNode;
}

export function BoardColumn({ title, label, count, limit, paused, onHold = 0, mark, foldable = false, wide = false, testID, children }: BoardColumnProps) {
  const t = useT();
  const theme = useTheme();
  const [open, setOpen] = useState(!foldable);
  const colour = mark === "over" ? theme.colors.error : theme.colors.onSurface;
  return (
    <View
      testID={testID}
      role="region"
      accessibilityLabel={label}
      style={{ ...(wide ? { width: "100%" } : { flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: BOARD_COLUMN_MIN_WIDTH }), gap: spacing.sm, padding: spacing.sm, borderRadius: shape.medium, borderWidth: 1, borderColor: theme.colors.outlineVariant }}
    >
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
        <Text variant="titleSmall" role="heading" aria-level={4}>
          {title}
        </Text>
        <Text variant="labelLarge" testID={`${testID}-count`}>
          {limit === undefined ? t("board.count", { count }) : t("board.countOfLimit", { count, limit })}
        </Text>
        {mark ? (
          <View testID={`${testID}-mark`} style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
            <AppIcon name={mark === "over" ? "alert-circle-outline" : "minus-circle-outline"} size={16} color={colour} />
            <Text variant="labelMedium" style={{ color: colour }}>
              {t(mark === "over" ? "board.over" : "board.full")}
            </Text>
          </View>
        ) : null}
        {paused > 0 ? (
          <Text variant="labelMedium" testID={`${testID}-paused`}>
            {t("board.paused", { count: paused })}
          </Text>
        ) : null}
        {onHold > 0 ? (
          <Text variant="labelMedium" testID={`${testID}-on-hold`}>
            {t("board.hold.count", { count: onHold })}
          </Text>
        ) : null}
      </View>
      {foldable && count > 0 ? <FoldToggle open={open} label={t(open ? "board.hide" : "board.show", { phase: title })} onToggle={() => setOpen(!open)} /> : null}
      {count + paused + onHold === 0 ? <Text variant="bodySmall">{t("board.columnEmpty")}</Text> : open ? children : null}
    </View>
  );
}
