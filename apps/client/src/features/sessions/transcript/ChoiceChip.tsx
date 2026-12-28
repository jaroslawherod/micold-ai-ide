// A compact choice (2174 FR-028, FR-036, contracts/client-ui.md): the kit's AppChip showing the current
// choice that opens a Menu of the options. The open menu registers in the overlay stack, so Escape
// closes it alone, and a dialog under it stays open.
import React, { useImperativeHandle } from "react";
import { View } from "react-native";
import { AppChip } from "../../../ui/AppChip";
import { AppMenu } from "../../../ui/AppMenu";
import { useMenuOverlay, type MenuHandle } from "../../../ui/useMenuOverlay";

export interface ChoiceChipOption {
  value: string;
  label: string;
}

export interface ChoiceChipProps {
  /** The chip's accessible name, naming the current choice, and its text unless `text` is shorter. */
  label: string;
  text?: string;
  value: string;
  options: readonly ChoiceChipOption[];
  /** Called with a picked option other than the current one (any picked option when `repick`). */
  onChange(value: string): void;
  /** Also call onChange for the current option: a pick that re-sends what the chip already shows. */
  repick?: boolean;
  disabled?: boolean;
  testID?: string;
  menu?: React.Ref<MenuHandle>;
}

export function ChoiceChip({ label, text, value, options, onChange, repick = false, disabled = false, testID, menu }: ChoiceChipProps) {
  // The menu is mounted only while open: Paper's Menu shows and hides on animation frames, so a
  // menu kept mounted can still be showing (or not yet) when the chip is pressed again.
  const { open, setOpen, anchorRef: chipRef } = useMenuOverlay<React.ComponentRef<typeof View>>(disabled);
  useImperativeHandle(menu, () => ({ open: () => setOpen(true) }), [setOpen]);
  const pick = (next: string) => {
    setOpen(false);
    if (repick || next !== value) onChange(next);
  };
  const chip = <AppChip ref={chipRef} testID={testID} label={text ?? label} accessibilityLabel={label} disabled={disabled} expanded={open} onPress={() => setOpen(true)} />;
  return (
    // The menu puts a view of its own around its anchor: this one keeps the chip's width, open or not.
    <View style={FIT}>
      {open ? (
        <AppMenu
          placement="over"
          onDismiss={() => setOpen(false)}
          anchor={chip}
          items={options.map((o) => ({ key: o.value, testID: testID ? `${testID}-${o.value}` : undefined, label: o.label, selected: o.value === value, onPress: () => pick(o.value) }))}
        />
      ) : (
        chip
      )}
    </View>
  );
}

// A long label (a full model name set elsewhere, #2344) ends in an ellipsis rather than overflowing a phone.
const FIT = { flexShrink: 1, minWidth: 0, maxWidth: "100%" } as const;
