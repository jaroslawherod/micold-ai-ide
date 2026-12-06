// A compact choice (2174 FR-028, FR-036, contracts/client-ui.md): a Paper Chip showing the current
// choice that opens a Menu of the options. The open menu registers in the overlay stack, so Escape
// closes it alone, and a dialog under it stays open.
import React, { useEffect, useRef, useState } from "react";
import { Chip, Menu, useTheme } from "react-native-paper";
import { push, type OverlayEntry } from "../platform/dialogStack";
import { useFocusRing } from "../platform/focusRing";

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
  const [open, setOpen] = useState(false);
  const entry = useRef<OverlayEntry>({ onDismiss: () => setOpen(false) });
  useEffect(() => {
    if (!open) return;
    return push(entry.current);
  }, [open]);
  // The menu is mounted only while open: Paper's Menu shows and hides on animation frames, so a
  // menu kept mounted can still be showing (or not yet) when the chip is pressed again.
  const chipRef = useRef<React.ComponentRef<typeof Chip>>(null);
  const wasOpen = useRef(false);
  const refocus = useRef(false);
  useEffect(() => {
    // Closed: the keyboard goes back to the chip, as Paper's own Menu does. A pick can disable the
    // chip while it is applied, so the focus waits until it is enabled again, unless the user has
    // put it elsewhere by then (Review A M1b F4).
    if (wasOpen.current && !open) refocus.current = true;
    wasOpen.current = open;
    if (!refocus.current || open || disabled) return;
    refocus.current = false;
    const active = typeof document === "undefined" ? null : document.activeElement;
    if (active && active !== document.body) return;
    // On the web the ref is the chip's wrapper; the focusable element is the button inside it.
    const node = chipRef.current as { focus?: () => void; querySelector?: (selector: string) => { focus?: () => void } | null } | null;
    (node?.querySelector?.("button, [tabindex]") ?? node)?.focus?.();
  }, [open, disabled]);
  const pick = (next: string) => {
    setOpen(false);
    if (repick || next !== value) onChange(next);
  };
  const chip = (
    <Chip ref={chipRef} testID={testID} compact disabled={disabled} onPress={() => setOpen(true)} onFocus={ring.onFocus} onBlur={ring.onBlur} style={ring.style} accessibilityRole="button" accessibilityLabel={label} accessibilityState={{ expanded: open, disabled }}>
      {label}
    </Chip>
  );
  if (!open) return chip;
  return (
    <Menu visible onDismiss={() => setOpen(false)} anchor={chip}>
      {options.map((o) => (
        <Menu.Item key={o.value} testID={testID ? `${testID}-${o.value}` : undefined} title={o.label} onPress={() => pick(o.value)} accessibilityState={{ selected: o.value === value }} />
      ))}
    </Menu>
  );
}
