// The slash-command list under the composer's field (#2061 M6b T232). Presentational: the composer
// owns the highlight and the keys. A session's rows (#2351) also show their kind and description; the
// list scrolls past a few rows and keeps the highlighted one in view.
import React from "react";
import { Pressable, ScrollView, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useKeepVisible } from "../../components/keepVisible";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { commandKey, type SlashCommand } from "./commands";

export interface CommandPaletteProps {
  rows: readonly SlashCommand[];
  highlighted: number;
  onPick(command: SlashCommand): void;
}

/** The menu's height before it scrolls: about six rows with a description each. */
const MAX_HEIGHT = 320;

const KIND: Record<NonNullable<SlashCommand["kind"]>, MessageId> = {
  skill: "commands.kind.skill",
  custom: "commands.kind.custom",
  built_in: "commands.kind.builtIn",
};

export function CommandPalette({ rows, highlighted, onPick }: CommandPaletteProps) {
  const t = useT();
  const theme = useTheme();
  const muted = { color: theme.colors.onSurfaceVariant };
  return (
    <View testID="command-palette" accessibilityLabel={t("commands.label")} style={{ gap: spacing.xs }}>
      <Text variant="labelSmall" style={muted}>
        {t("commands.note")}
      </Text>
      {rows.length === 0 ? <Text variant="bodySmall">{t("commands.none")}</Text> : null}
      <ScrollView testID="command-list" role="menu" style={{ maxHeight: MAX_HEIGHT }}>
        {rows.map((c, i) => (
          <CommandRow key={commandKey(c)} command={c} highlighted={i === highlighted} onPick={onPick} />
        ))}
      </ScrollView>
    </View>
  );
}

function CommandRow({ command: c, highlighted, onPick }: { command: SlashCommand; highlighted: boolean; onPick(command: SlashCommand): void }) {
  const t = useT();
  const theme = useTheme();
  const muted = { color: theme.colors.onSurfaceVariant };
  // An arrow key moves the highlight to a row that may be outside the menu's window.
  const ref = useKeepVisible(highlighted);
  return (
    <Pressable
      ref={ref as React.Ref<never>}
      testID={`command-row-${c.name}`}
      role="menuitem"
      accessibilityState={{ selected: highlighted }}
      onPress={() => onPick(c)}
      style={{ paddingVertical: spacing.xs, paddingHorizontal: spacing.sm, backgroundColor: highlighted ? theme.colors.secondaryContainer : undefined }}
    >
      <View style={{ flexDirection: "row", gap: spacing.sm, alignItems: "baseline" }}>
        <Text variant="bodyMedium">/{c.name}</Text>
        {c.kind ? (
          <Text variant="labelSmall" style={muted}>
            {t(KIND[c.kind])}
          </Text>
        ) : null}
        {c.terminalOnly ? (
          <Text variant="labelSmall" style={muted}>
            {t("commands.terminalOnly")}
          </Text>
        ) : null}
      </View>
      {c.description ? (
        <Text variant="bodySmall" style={muted} numberOfLines={2}>
          {c.description}
        </Text>
      ) : null}
      {c.terminalOnly ? (
        <Text variant="bodySmall" style={muted}>
          {t(c.terminalOnly)}
        </Text>
      ) : null}
    </Pressable>
  );
}
