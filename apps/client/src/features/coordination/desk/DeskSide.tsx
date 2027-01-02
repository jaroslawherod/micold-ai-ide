// The desk's right column (#2989): one focusable region that scrolls alone, on a width the user sets by its
// start edge (`ResizeHandle`), remembered as `sideWidth`. `maxWidth` caps what is shown and dragged, not
// the remembered width.
import React, { useState, type ReactNode } from "react";
import { ScrollView, View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import { preferences, usePreferences } from "../../../platform/preferences";
import { DESK_SIDE_MAX_WIDTH, DESK_SIDE_MIN_WIDTH, DESK_SIDE_WIDTH } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { ResizeHandle } from "../../platform/shell/ResizeHandle";

export function DeskSide({ maxWidth, label, children }: { maxWidth: number; label: string; children: ReactNode }) {
  const t = useT();
  const { colors } = useTheme();
  const width = usePreferences((s) => s.sideWidth);
  // The width while a drag is under way; the remembered one otherwise.
  const [live, setLive] = useState<number | undefined>(undefined);
  const max = Math.max(DESK_SIDE_MIN_WIDTH, Math.min(DESK_SIDE_MAX_WIDTH, maxWidth));
  const shown = Math.min(live ?? width, max);
  const choose = (v: number) => {
    setLive(undefined);
    preferences.getState().setSideWidth(v);
  };
  return (
    <View testID="desk-side-column" style={{ flexShrink: 0, width: shown, borderStartWidth: 1, borderColor: colors.outlineVariant }}>
      <ResizeHandle
        testID="desk-side-resize"
        edge="start"
        value={shown}
        min={DESK_SIDE_MIN_WIDTH}
        max={max}
        label={t("desk.side.resize")}
        onChange={setLive}
        onCommit={(v) => {
          // At the cap nothing was chosen: the remembered, wider width stays.
          if (v === Math.min(width, max)) setLive(undefined);
          else choose(v);
        }}
        onReset={() => choose(DESK_SIDE_WIDTH)}
      />
      <ScrollView testID="desk-side" role="region" accessibilityLabel={label} tabIndex={0} contentContainerStyle={{ gap: spacing.lg, padding: spacing.md }}>
        {children}
      </ScrollView>
    </View>
  );
}
