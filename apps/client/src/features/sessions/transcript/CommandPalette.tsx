// The slash-command list under the composer's field (#2061 M6b T232). Presentational: the composer
// owns the highlight and the keys, and scrolls the highlighted row into view (#3030).
import React, { useEffect, useRef } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import type { Measurable } from "../../../platform/reveal";
import { spacing } from "../../../theme/tokens.generated";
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
  const muted = { color: theme.colors.onSurfaceVariant };
  return (
    <View testID="command-palette" accessibilityLabel={t("commands.label")} style={{ gap: spacing.xs }}>
      <Text variant="labelSmall" style={muted}>
        {t("commands.note")}
      </Text>
      {rows.length === 0 ? <Text variant="bodySmall">{t("commands.none")}</Text> : null}
      <View role="menu">
        {rows.map((c, i) => (
          <Pressable
            key={c.name}
            {...(i === highlighted ? { ref: row } : {})}
            testID={`command-row-${c.name}`}
            role="menuitem"
            accessibilityState={{ selected: i === highlighted }}
            onPress={() => onPick(c)}
            style={{ paddingVertical: spacing.xs, paddingHorizontal: spacing.sm, backgroundColor: i === highlighted ? theme.colors.secondaryContainer : undefined }}
          >
            <View style={{ flexDirection: "row", gap: spacing.sm }}>
              <Text variant="bodyMedium">/{c.name}</Text>
              {c.terminalOnly ? (
                <Text variant="labelSmall" style={muted}>
                  {t("commands.terminalOnly")}
                </Text>
              ) : null}
            </View>
            {c.terminalOnly ? (
              <Text variant="bodySmall" style={muted}>
                {t(c.terminalOnly)}
              </Text>
            ) : null}
          </Pressable>
        ))}
      </View>
    </View>
  );
}
