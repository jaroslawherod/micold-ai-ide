// The kit's table (3069 FR-209): a header row and one row per item, the columns sharing the width by
// their `flex`. Under `BREAKPOINT` of its own width the rows stack into a list, where a column that is
// `named` says its name before its value, and a row's null cell is left out. A caller with many columns
// sets the stacking width higher (`stackBelow`), and a cell reads which way it is drawn. Flat, with a 1 px `outlineVariant` line between rows. A cell
// holds its own controls: the row itself does nothing.
import React, { createContext, useContext, useState, type ReactNode } from "react";
import { useWindowDimensions, View, type LayoutChangeEvent } from "react-native";
import { useTheme } from "react-native-paper";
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

const Stacked = createContext(false);
/** Whether the cell that asks is in a stacked row. */
export const useTableStacked = (): boolean => useContext(Stacked);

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
            <View key={c.id} testID={testID && `${testID}-head-${c.id}`} role="columnheader" style={{ flexGrow: c.flex, flexShrink: 1, flexBasis: 0, minWidth: c.min ?? 0 }}>
              <AppText role="caption" tone="muted">
                {c.label}
              </AppText>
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
              <View key={c.id} testID={testID && `${testID}-cell-${row.key}-${c.id}`} role="cell" style={{ flexGrow: c.flex, flexShrink: 1, flexBasis: 0, minWidth: c.min ?? 0, gap: spacing.xs }}>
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
