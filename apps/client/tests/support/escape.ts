// One Escape keydown through the overlay stack, as the browser's window listener would deliver it.
// The native test renderer has no `window` events, so component tests call the handler directly.
import { act } from "@testing-library/react-native";
import { handleKeyDown } from "../../src/platform/dialogStack";

/** Presses Escape; resolves to whether an overlay took the key. */
export async function pressEscape(): Promise<boolean> {
  let taken = false;
  const e = { key: "Escape", defaultPrevented: false, preventDefault: () => (taken = true) };
  await act(async () => handleKeyDown(e));
  return taken;
}
