// The kit's table (3069 FR-209): a header row and one row per item, the columns sharing the width by
// their `flex`. Under `BREAKPOINT` of its own width the rows stack into a list, where a column that is
// `named` says its name before its value, and a row's null cell is left out. A caller with many columns
// sets the stacking width higher (`stackBelow`), and a cell reads which way it is drawn. Flat, with a 1 px `outlineVariant` line between rows. A cell
// holds its own controls: the row itself does nothing.
import React, { createContext, useContext, useState, type ReactNode } from "react";
import { Pressable, useWindowDimensions, View, type LayoutChangeEvent } from "react-native";
import { useTheme } from "react-native-paper";
import { useFocusRing } from "../platform/focusRing";
import { BREAKPOINT } from "../theme/layout";
import { spacing } from "../theme/tokens.generated";
import { AppText } from "./AppText";

export interface AppTableColumn {
  id: string;
  /** The header's words. */
  label: string;
  /** The column's share of the width. */
  flex: number;
  /** The least width it is read at, in px, taken from the shares of the others. */
  min?: number;
  /** Stacked, its value follows its name: it would not say what it is without it. */
  named?: boolean;
  /** Numbers: in a table they end where the column ends (R-TYPE, contracts/ui.md). */
  numeric?: boolean;
  /** The head is a button that sorts by the column (R-CHIP-1): its accessible name, how the table
   * stands sorted by it, and what a press does. Stacked rows have no head: the caller offers the sort. */
  sort?: { label: string; direction?: "ascending" | "descending"; onPress(): void };
}

export interface AppTableRow {
  key: string;
  testID?: string;
  /** One per column, in the columns' order. */
  cells: readonly ReactNode[];
  /** Greyed: over and done with. */
  dimmed?: boolean;
}

export interface AppTableProps {
  /** The table's accessible name. */
  label: string;
  columns: readonly AppTableColumn[];
  rows: readonly AppTableRow[];
  /** The table's own width under which its rows stack. */
  stackBelow?: number;
  testID?: string;
}

const DIMMED = 0.6;
/** A row's height (R-DENS-1). */
const ROW_HEIGHT = 30;

const Stacked = createContext(false);
/** Whether the cell that asks is in a stacked row. */
export const useTableStacked = (): boolean => useContext(Stacked);

function Head({ column: { label, sort, numeric } }: { column: AppTableColumn }) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const words = (
    <AppText role="caption" tone="muted">
      {label}
      {sort?.direction ? (sort.direction === "descending" ? " \u2193" : " \u2191") : ""}
    </AppText>
  );
  if (!sort) return words;
  return (
    <Pressable role="button" accessibilityLabel={sort.label} onPress={sort.onPress} onFocus={ring.onFocus} onBlur={ring.onBlur} style={[{ minHeight: ROW_HEIGHT, justifyContent: "center", alignItems: numeric ? "flex-end" : undefined }, ring.style]}>
      {words}
    </Pressable>
  );
}

export function AppTable({ label, columns, rows, stackBelow = BREAKPOINT, testID }: AppTableProps) {
  const theme = useTheme();
  const window = useWindowDimensions().width;
  const [measured, setMeasured] = useState<number | null>(null);
  const stacked = (measured ?? window) < stackBelow;
  const line = { borderBottomWidth: 1, borderColor: theme.colors.outlineVariant };
  return (
    <Stacked.Provider value={stacked}>
    <View testID={testID} role={stacked ? "list" : "table"} accessibilityLabel={label} onLayout={(e: LayoutChangeEvent) => setMeasured(e.nativeEvent.layout.width)}>
      {stacked ? null : (
        <View role="row" style={[{ flexDirection: "row", gap: spacing.sm, paddingVertical: spacing.xs }, line]}>
          {columns.map((c) => (
            <View key={c.id} testID={testID && `${testID}-head-${c.id}`} role="columnheader" aria-sort={c.sort?.direction} style={{ flexGrow: c.flex, flexShrink: 1, flexBasis: 0, minWidth: c.min ?? 0, alignItems: c.numeric ? "flex-end" : undefined }}>
              <Head column={c} />
            </View>
          ))}
        </View>
      )}
      {rows.map((row) => (
        <View
          key={row.key}
          testID={row.testID}
          role={stacked ? "listitem" : "row"}
          style={[stacked ? { gap: spacing.xs } : { flexDirection: "row", alignItems: "flex-start", gap: spacing.sm }, { paddingVertical: spacing.sm, opacity: row.dimmed ? DIMMED : 1 }, line]}
        >
          {row.cells.map((cell, at) => {
            const c = columns[at]!;
            if (stacked && (cell === null || cell === undefined || cell === false)) return null;
            return stacked ? (
              <View key={c.id} style={c.named ? { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs } : { gap: spacing.xs }}>
                {c.named ? (
                  <AppText role="caption" tone="muted">
                    {c.label}
                  </AppText>
                ) : null}
                {cell}
              </View>
            ) : (
              <View key={c.id} testID={testID && `${testID}-cell-${row.key}-${c.id}`} role="cell" style={{ flexGrow: c.flex, flexShrink: 1, flexBasis: 0, minWidth: c.min ?? 0, gap: spacing.xs, alignItems: c.numeric ? "flex-end" : undefined }}>
                {cell}
              </View>
            );
          })}
        </View>
      ))}
    </View>
    </Stacked.Provider>
  );
}
