// The long texts of a worker setting (#2996 T094): a start-up script, instructions, an addition. Each is plain
// text on the code surface and folds out in place, from the start when it is short.
import React, { useState } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { AppTheme } from "../../theme/buildTheme";
import { shape, spacing } from "../../theme/tokens.generated";
import { AppText } from "../../ui";
import { FoldToggle } from "../../ui/FoldToggle";
import { linesOf, visible } from "./workerTuning";

const SHORT_LINES = 12;
const SHORT_LENGTH = 800;

/** Whether `text` can be read without folding it out. */
export const isShort = (text: string): boolean => text.length <= SHORT_LENGTH && linesOf(text) <= SHORT_LINES;

/** A part under its own label; `spoken` when the label does not say of what it is. */
export function Folded({ label, spoken, open: initially = false, children }: { label: string; spoken?: string; open?: boolean; children: React.ReactNode }) {
  const [open, setOpen] = useState(initially);
  return (
    <View style={{ gap: spacing.xs }}>
      <FoldToggle open={open} label={label} {...(spoken ? { accessibilityLabel: spoken } : {})} onToggle={() => setOpen(!open)} />
      {open ? children : null}
    </View>
  );
}

export function PlainText({ text, testID }: { text: string; testID: string }) {
  const { extraColors } = useTheme<AppTheme>();
  return (
    <View style={{ padding: spacing.sm, borderRadius: shape.small, backgroundColor: extraColors.surfaceContainer }}>
      <AppText role="code" selectable testID={testID}>
        {visible(text)}
      </AppText>
    </View>
  );
}
