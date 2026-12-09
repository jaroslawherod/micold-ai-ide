// The overlay stack (2174 FR-009, research R4): every open dialog, modal drawer and menu registers
// here, so one Escape closes only the topmost overlay, and never one that is busy with a request.
// One `keydown` listener on `window` serves the whole stack; it is added with the first entry, in the
// capture phase, because react-native-web's TextInput stops the key from bubbling out of a field. So it
// sees the key before any widget in a dialog: none of them can take Escape first.

/** An open overlay. `busy` is read when the key arrives, so the owner may update it in place. */
export interface OverlayEntry {
  onDismiss(): void;
  busy?: boolean;
}

/** The part of a keyboard event the stack reads. */
export interface KeyLike {
  key: string;
  /** An input method is composing: its Escape cancels the composition, not the dialog. */
  isComposing?: boolean;
  defaultPrevented: boolean;
  preventDefault(): void;
}

const stack: OverlayEntry[] = [];
let listening = false;

/** Takes an Escape for the topmost overlay: dismisses it unless busy. Other keys, an Escape that ends an IME composition, or a key already taken (another capture listener on `window`) are left alone. */
export function handleKeyDown(e: KeyLike): void {
  if (e.key !== "Escape" || e.isComposing || e.defaultPrevented) return;
  const top = stack[stack.length - 1];
  if (!top) return;
  e.preventDefault();
  if (!top.busy) top.onDismiss();
}

function listen() {
  if (listening || typeof window === "undefined" || typeof window.addEventListener !== "function") return;
  window.addEventListener("keydown", handleKeyDown, true);
  listening = true;
}

/** Registers an open overlay on top of the stack; returns the function that unregisters it. */
export function push(entry: OverlayEntry): () => void {
  listen();
  stack.push(entry);
  return () => remove(entry);
}

/** Unregisters an overlay, wherever it sits in the stack. */
export function remove(entry: OverlayEntry): void {
  const at = stack.lastIndexOf(entry);
  if (at >= 0) stack.splice(at, 1);
}

/** How many overlays are open. */
export function depth(): number {
  return stack.length;
}

/** Whether no overlay is open (the gate for global shortcuts). */
export function isEmpty(): boolean {
  return stack.length === 0;
}

/** Whether `entry` is the topmost open overlay (a modal's focus trap pauses under another). */
export function isTop(entry: OverlayEntry): boolean {
  return stack[stack.length - 1] === entry;
}
