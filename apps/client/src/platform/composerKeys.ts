// Whether a plain Enter sends the composer's prompt (#2208). On the web it does, with Alt+Enter or
// Shift+Enter for a new line. A touch-only device (no hover, a coarse pointer) and native keep Enter as a
// new line and send with the Send button: the web cannot tell whether a hardware keyboard is attached.
import { Platform } from "react-native";

const TOUCH_ONLY = "(hover: none) and (pointer: coarse)";

/** Whether a plain Enter sends in the composer on this device. Read at each key press, not cached. */
export function enterSends(): boolean {
  if (Platform.OS !== "web") return false;
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return true;
  try {
    return !window.matchMedia(TOUCH_ONLY).matches;
  } catch {
    return true;
  }
}
