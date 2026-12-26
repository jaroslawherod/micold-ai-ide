// A compact choice (2174 FR-028, FR-036, contracts/client-ui.md): a Paper Chip showing the current
// choice that opens a Menu of the options. The open menu registers in the overlay stack, so Escape
// closes it alone, and a dialog under it stays open.
import React from "react";
import { StyleSheet } from "react-native";
import { Chip, useTheme } from "react-native-paper";
import { AppMenu } from "../../../ui/AppMenu";
import { useMenuOverlay } from "../../../ui/useMenuOverlay";
import { useFocusRing } from "../../../platform/focusRing";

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
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  // The menu is mounted only while open: Paper's Menu shows and hides on animation frames, so a
  // menu kept mounted can still be showing (or not yet) when the chip is pressed again.
  // On the web the ref is the chip's wrapper; the focusable element is the button inside it.
  const { open, setOpen, anchorRef: chipRef } = useMenuOverlay<React.ComponentRef<typeof Chip>>(disabled);
  const pick = (next: string) => {
    setOpen(false);
    if (repick || next !== value) onChange(next);
  };
  const chip = (
    <Chip ref={chipRef} testID={testID} compact disabled={disabled} onPress={() => setOpen(true)} onFocus={ring.onFocus} onBlur={ring.onBlur} style={[styles.fit, ring.style]} accessibilityRole="button" accessibilityLabel={label} accessibilityState={{ expanded: open, disabled }}>
      {label}
    </Chip>
  );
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

// A long label (a full model name set elsewhere, #2344) ends in an ellipsis rather than overflowing a phone.
const styles = StyleSheet.create({ fit: { maxWidth: "100%" } });
