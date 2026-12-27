// The slash-command list under the composer's field (#2061 M6b T232). Presentational: the composer
// owns the highlight and the keys, and scrolls the highlighted row into view (#3030).
import React, { useEffect, useRef } from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import type { Measurable } from "../../../platform/reveal";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AppCard } from "../../../ui/AppCard";
import { AppText } from "../../../ui/AppText";
import type { SlashCommand } from "./commands";

export interface CommandPaletteProps {
  rows: readonly SlashCommand[];
  highlighted: number;
  onPick(command: SlashCommand): void;
  /** Given the highlighted row whenever it changes. */
  onHighlight?(row: Measurable | null): void;
}

export function CommandPalette({ rows, highlighted, onPick, onHighlight }: CommandPaletteProps) {
  const t = useT();
  const theme = useTheme();
  const row = useRef<React.ComponentRef<typeof View>>(null);
  const name = rows[highlighted]?.name;
  useEffect(() => onHighlight?.(row.current as unknown as Measurable | null), [name, onHighlight]);
  return (
    <View testID="command-palette" accessibilityLabel={t("commands.label")}>
      <AppCard padding="sm" gap="xs">
        <AppText role="caption" tone="muted">
          {t("commands.note")}
        </AppText>
        {rows.length === 0 ? <AppText role="caption">{t("commands.none")}</AppText> : null}
        <View role="menu">
          {rows.map((c, i) => (
            <Pressable
              key={c.name}
              {...(i === highlighted ? { ref: row } : {})}
              testID={`command-row-${c.name}`}
              role="menuitem"
              accessibilityState={{ selected: i === highlighted }}
              onPress={() => onPick(c)}
              style={{ paddingVertical: spacing.xs, paddingHorizontal: spacing.sm, borderRadius: shape.small, backgroundColor: i === highlighted ? theme.colors.primaryContainer : undefined }}
            >
              <View style={{ flexDirection: "row", gap: spacing.sm }}>
                <AppText>/{c.name}</AppText>
                {c.terminalOnly ? (
                  <AppText role="caption" tone="muted">
                    {t("commands.terminalOnly")}
                  </AppText>
                ) : null}
              </View>
              {c.terminalOnly ? (
                <AppText role="caption" tone="muted">
                  {t(c.terminalOnly)}
                </AppText>
              ) : null}
            </Pressable>
          ))}
        </View>
      </AppCard>
    </View>
  );
}
