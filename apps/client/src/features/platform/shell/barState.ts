// The bar shows one state (3069 FR-023). Pure.
import type { BarParts, BarStateMark } from "./barSlot";

/** A coordinator that is not running says so itself; else the shown conversation's run, else the
 * session's or the screen's own state. */
export function barState({ screen, session, run }: BarParts): BarStateMark | undefined {
  if (screen?.overridesRun && screen.state) return screen.state;
  return run?.state ?? session?.state ?? screen?.state;
}
