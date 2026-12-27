// A compact choice (2174 FR-028, FR-036, contracts/client-ui.md): the kit's AppChip showing the current
// choice that opens a Menu of the options. The open menu registers in the overlay stack, so Escape
// closes it alone, and a dialog under it stays open.
import React from "react";
import type { View } from "react-native";
import { AppChip } from "../../../ui/AppChip";
import { AppMenu } from "../../../ui/AppMenu";
import { useMenuOverlay } from "../../../ui/useMenuOverlay";

export interface ChoiceChipOption {
  value: string;
  label: string;
}

export interface ChoiceChipProps {
  /** The chip's text and accessible name, naming the current choice. */
  label: string;
  value: string;
  options: readonly ChoiceChipOption[];
  /** Called with a picked option other than the current one (any picked option when `repick`). */
  onChange(value: string): void;
  /** Also call onChange for the current option: a pick that re-sends what the chip already shows. */
  repick?: boolean;
  disabled?: boolean;
  testID?: string;
}

export function ChoiceChip({ label, value, options, onChange, repick = false, disabled = false, testID }: ChoiceChipProps) {
  // The menu is mounted only while open: Paper's Menu shows and hides on animation frames, so a
  // menu kept mounted can still be showing (or not yet) when the chip is pressed again.
  const { open, setOpen, anchorRef: chipRef } = useMenuOverlay<React.ComponentRef<typeof View>>(disabled);
  const pick = (next: string) => {
    setOpen(false);
    if (repick || next !== value) onChange(next);
  };
  const chip = <AppChip ref={chipRef} testID={testID} label={label} disabled={disabled} expanded={open} onPress={() => setOpen(true)} />;
  if (!open) return chip;
  return (
    <AppMenu
      placement="over"
      onDismiss={() => setOpen(false)}
      anchor={chip}
      items={options.map((o) => ({ key: o.value, testID: testID ? `${testID}-${o.value}` : undefined, label: o.label, selected: o.value === value, onPress: () => pick(o.value) }))}
    />
  );
}
