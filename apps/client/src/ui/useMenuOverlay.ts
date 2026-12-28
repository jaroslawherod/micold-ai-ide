// The open / push / refocus behaviour every anchored Paper Menu here shares (ChoiceChip, OverflowMenu,
// SelectField): an open menu registers in the overlay stack, so Escape closes it alone and a dialog
// under it stays open; closing puts the keyboard back on the anchor, once it is enabled again, unless
// the user (or an overlay the pick opened, as the Bypass confirmation) has the focus by then.
import { useEffect, useRef, useState } from "react";
import { depth, push, type OverlayEntry } from "../platform/dialogStack";

type Focusable = { focus?: () => void; querySelector?: (selector: string) => Focusable | null };

/** Opens a menu from elsewhere, as a press on its anchor does (#2333); `item` is a choice item of an OverflowMenu. */
export interface MenuHandle {
  open(item?: string): void;
}

export interface MenuOverlay<N> {
  open: boolean;
  setOpen(open: boolean): void;
  /** Attach to the anchor: the node, or a wrapper around the focusable element. */
  anchorRef: React.RefObject<N | null>;
}

/** `disabled`: the anchor is disabled; a refocus waits until it is enabled again (a pick can disable it while applied). */
export function useMenuOverlay<N>(disabled = false): MenuOverlay<N> {
  const [open, setOpen] = useState(false);
  const entry = useRef<OverlayEntry>({ onDismiss: () => setOpen(false) });
  const level = useRef(0);
  useEffect(() => {
    if (!open) return;
    const remove = push(entry.current);
    level.current = depth();
    return remove;
  }, [open]);
  const anchorRef = useRef<N>(null);
  const wasOpen = useRef(false);
  const refocus = useRef(false);
  useEffect(() => {
    if (wasOpen.current && !open) refocus.current = true;
    wasOpen.current = open;
    if (!refocus.current || open || disabled) return;
    refocus.current = false;
    // After this commit's effects: a pick that opened an overlay has pushed it by then.
    void Promise.resolve().then(() => {
      if (depth() >= level.current) return;
      const active = typeof document === "undefined" ? null : document.activeElement;
      if (active && active !== document.body) return;
      const node = anchorRef.current as Focusable | null;
      (node?.querySelector?.("button, [tabindex]") ?? node)?.focus?.();
    });
  }, [open, disabled]);
  return { open, setOpen, anchorRef: anchorRef as React.RefObject<N | null> };
}
