// A menu of actions behind an icon button (2174 FR-036, contracts/client-ui.md OverflowMenu): an
// IconAction ("dots-vertical" by default) that opens a Paper Menu of `items`. The open menu registers
// in the overlay stack, so Escape closes it alone, even over a dialog; closing returns the keyboard to
// the button. Destructive items show in the error colour.
import React from "react";
import type { View } from "react-native";
import { Menu, useTheme } from "react-native-paper";
import { useMenuOverlay } from "./useMenuOverlay";
import { IconAction } from "./IconAction";

export interface OverflowMenuItem {
  id: string;
  label: string;
  icon?: string;
  onPress(): void;
  destructive?: boolean;
  disabled?: boolean;
}

export interface OverflowMenuProps {
  /** The button's accessible name and tooltip. */
  label: string;
  items: readonly OverflowMenuItem[];
  /** The button's icon; "dots-vertical" unless the menu is the account's or the like. */
  icon?: string;
  /** False: the button is out of the tab order (see IconAction). */
  tabbable?: boolean;
  /** The 32 px button (see IconAction), for a tree row. */
  compact?: boolean;
  testID?: string;
}

export function OverflowMenu({ label, items, icon = "dots-vertical", tabbable = true, compact, testID }: OverflowMenuProps) {
  const theme = useTheme();
  // The ref is Paper's button container; on the web the focusable pressable is inside it.
  const { open, setOpen, anchorRef: button } = useMenuOverlay<React.ComponentRef<typeof View>>();
  const anchor = <IconAction ref={button} icon={icon} label={label} onPress={() => setOpen(true)} expanded={open} tabbable={tabbable} compact={compact} testID={testID} />;
  // Mounted only while open, as ChoiceChip's: Paper's Menu shows and hides on animation frames.
  if (!open) return anchor;
  return (
    <Menu visible onDismiss={() => setOpen(false)} anchor={anchor} anchorPosition="bottom">
      {items.map((item) => (
        <Menu.Item
          key={item.id}
          testID={item.id}
          title={item.label}
          leadingIcon={item.icon}
          disabled={item.disabled}
          titleStyle={item.destructive ? { color: theme.colors.error } : undefined}
          onPress={() => {
            setOpen(false);
            item.onPress();
          }}
        />
      ))}
    </Menu>
  );
}
