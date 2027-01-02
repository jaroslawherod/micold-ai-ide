// One column of a board (#2814 FR-050): its name, `n/limit`, how many items are paused, without a place
// or on hold beside it, a full or over-full mark as an icon with words, and its cards or an empty line.
// A foldable column starts folded.
import React, { useState, type ReactNode } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../i18n/IntlProvider";
import { BOARD_COLUMN_MIN_WIDTH } from "../../theme/layout";
import { shape, spacing } from "../../theme/tokens.generated";
import { AppText } from "../../ui/AppText";
import { FoldToggle } from "../../ui/FoldToggle";
import { Mark } from "./Mark";

export interface BoardColumnProps {
  title: string;
  /** The region's accessible name: the title with the board it is on. */
  label: string;
  count: number;
  limit?: number;
  paused: number;
  /** The items that gave their place up, as their worker is dead (#2904). */
  released?: number;
  /** The items on hold (#2956). */
  onHold?: number;
  mark?: "full" | "over";
  foldable?: boolean;
  /** Fills the width given to it (a phone) instead of an equal share of its row. */
  wide?: boolean;
  testID: string;
  children?: ReactNode;
}

export function BoardColumn({ title, label, count, limit, paused, released = 0, onHold = 0, mark, foldable = false, wide = false, testID, children }: BoardColumnProps) {
  const t = useT();
  const theme = useTheme();
  const [open, setOpen] = useState(!foldable);
  return (
    <View
      testID={testID}
      role="region"
      accessibilityLabel={label}
      style={{ ...(wide ? { width: "100%" } : { flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: BOARD_COLUMN_MIN_WIDTH }), gap: spacing.sm, padding: spacing.sm, borderRadius: shape.medium, borderWidth: 1, borderColor: theme.colors.outlineVariant }}
    >
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
        <AppText role="bodyStrong" accessibilityRole="header" level={4}>
          {title}
        </AppText>
        <AppText role="label" testID={`${testID}-count`}>
          {limit === undefined ? t("board.count", { count }) : t("board.countOfLimit", { count, limit })}
        </AppText>
        {mark ? <Mark testID={`${testID}-mark`} icon={mark === "over" ? "alert-circle-outline" : "minus-circle-outline"} tone={mark === "over" ? "danger" : "muted"} text={t(mark === "over" ? "board.over" : "board.full")} /> : null}
        {paused > 0 ? (
          <AppText role="labelMedium" testID={`${testID}-paused`}>
            {t("board.paused", { count: paused })}
          </AppText>
        ) : null}
        {released > 0 ? (
          <AppText role="labelMedium" testID={`${testID}-released`}>
            {t("board.released.count", { count: released })}
          </AppText>
        ) : null}
        {onHold > 0 ? (
          <AppText role="labelMedium" testID={`${testID}-on-hold`}>
            {t("board.hold.count", { count: onHold })}
          </AppText>
        ) : null}
      </View>
      {foldable && count > 0 ? <FoldToggle open={open} label={t(open ? "board.hide" : "board.show", { phase: title })} onToggle={() => setOpen(!open)} /> : null}
      {count + paused + released + onHold === 0 && React.Children.count(children) === 0 ? <AppText role="caption" tone="muted">{t("board.columnEmpty")}</AppText> : open ? children : null}
    </View>
  );
}
