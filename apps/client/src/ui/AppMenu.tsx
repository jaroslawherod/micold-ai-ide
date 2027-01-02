// The kit's open menu (#2381 M5.9, R-MENU-1): Paper's Menu, for its placement beside the anchor, drawn as
// the kit's floating surface with `bodyMedium` items. `useMenuOverlay` holds whether it is open; mount it
// only while it is, since Paper's Menu shows and hides on animation frames.
import React, { Fragment, type ReactNode } from "react";
import { View } from "react-native";
import { Menu, useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { sansFamily } from "../platform/fonts";
import { shape, spacing, typeScale } from "../theme/tokens.generated";
import { AppIcon } from "./AppIcon";
import { AppText } from "./AppText";
import { FIXED, floatingShadow } from "./floating";

export interface AppMenuItem {
  key: string;
  label: string;
  icon?: string;
  /** Shown in the error colour. */
  destructive?: boolean;
  disabled?: boolean;
  /** Why it is disabled, shown under its label. */
  disabledReason?: string;
  /** A line above it sets it apart from the items before it. */
  divider?: boolean;
  /** One option of a choice: sets the selected state; the chosen one has the selection fill. */
  selected?: boolean;
  /** A check mark at the end, for a field or a menu item that lists its values. */
  checked?: boolean;
  testID?: string;
  onPress(): void;
  /** A line to read, not to press: `label` as secondary text. */
  note?: boolean;
  /** A note that takes the menu's width and does not widen it, announced when it appears (#3414). */
  wraps?: boolean;
}

export interface AppMenuProps {
  anchor: ReactNode;
  items: readonly AppMenuItem[];
  onDismiss(): void;
  /** Where the menu opens: over the anchor, or under it. */
  placement?: "over" | "under";
}

/** Where Paper's item starts its label after an icon. */
const LABEL_START = 48;
const ITEM_HEIGHT = 40;
const ICON_SIZE = 20;

export function AppMenu({ anchor, items, onDismiss, placement = "under" }: AppMenuProps) {
  const theme = useTheme<AppTheme>();
  const { colors, extraColors } = theme;
  const icon = (name: string | undefined, color: string) => (name ? () => <AppIcon name={name} size={ICON_SIZE} color={color} /> : undefined);
  return (
    <Menu
      visible
      testID="app-menu"
      onDismiss={onDismiss}
      anchor={anchor}
      anchorPosition={placement === "under" ? "bottom" : undefined}
      style={FIXED}
      contentStyle={[
        { backgroundColor: extraColors.surfaceContainerLow, borderColor: colors.outlineVariant, borderWidth: 1, borderRadius: shape.medium, paddingVertical: spacing.xs },
        floatingShadow(theme, 2),
      ]}
    >
      {items.map((item) => {
        const ink = item.disabled ? colors.onSurfaceDisabled : item.destructive ? colors.error : colors.onSurface;
        const why = item.disabled ? item.disabledReason : undefined;
        const line = item.divider ? <View testID={item.testID ? `${item.testID}-divider` : undefined} style={{ height: 1, marginVertical: spacing.xs, backgroundColor: colors.outlineVariant }} /> : null;
        if (item.note)
          return (
            <Fragment key={item.key}>
              {line}
              <View testID={item.testID} style={[{ paddingHorizontal: spacing.md, paddingVertical: spacing.xs }, item.wraps ? { width: 0, minWidth: "100%" } : null]}>
                <AppText role="caption" tone="muted" live={item.wraps ?? false}>
                  {item.label}
                </AppText>
              </View>
            </Fragment>
          );
        return (
          <Fragment key={item.key}>
            {line}
            <Menu.Item
              testID={item.testID}
              title={item.label}
              {...(why ? { accessibilityLabel: `${item.label} — ${why}` } : {})}
              leadingIcon={icon(item.icon, item.disabled || item.destructive ? ink : colors.onSurfaceVariant)}
              trailingIcon={icon(item.checked ? "check" : undefined, colors.primary)}
              disabled={item.disabled}
              onPress={item.onPress}
              accessibilityState={item.selected === undefined ? undefined : { selected: item.selected }}
              style={{ height: ITEM_HEIGHT, backgroundColor: item.selected ? colors.primaryContainer : undefined }}
              containerStyle={{ alignItems: "center" }}
              titleStyle={{ color: ink, fontFamily: sansFamily, fontSize: typeScale.bodyMedium.size, lineHeight: typeScale.bodyMedium.lineHeight }}
            />
            {why ? (
              // Under the label: Paper's item has one line.
              <View style={{ paddingStart: item.icon ? LABEL_START : spacing.md, paddingEnd: spacing.md, paddingBottom: spacing.sm }}>
                <AppText role="caption" tone="muted">
                  {why}
                </AppText>
              </View>
            ) : null}
          </Fragment>
        );
      })}
    </Menu>
  );
}
