// Which coordinator the desk shows (#2989 FR-002, data-model.md *Selection*). The address names it; the
// browser remembers the one shown last, for a visit to the main address, and each window its own, for the
// way back from "All sessions" and Settings.
import type { CoordinatorView } from "@micold/protocol";
import { browserStorage, safeRead, safeWrite, windowStorage } from "../../../platform/storage";

export const LAST_KEY = "micold.coordinator.last";
export const WINDOW_KEY = "micold.coordinator.window";

/**
 * The coordinator to show: the one the address names, else the first when it names none that exists;
 * without an address the remembered one, else the first. Undefined when there are none.
 */
export function resolveSelection(coordinators: readonly CoordinatorView[], id: string | undefined, remembered: string | undefined): string | undefined {
  const wanted = id ?? remembered;
  return (coordinators.find((c) => c.id === wanted) ?? coordinators[0])?.id;
}

/** Records the existing coordinator the desk shows now. */
export function rememberShown(id: string): void {
  safeWrite(browserStorage(), LAST_KEY, id);
  safeWrite(windowStorage(), WINDOW_KEY, id);
}

/** The coordinator shown last in this browser, by any window. */
export const lastShown = (): string | undefined => safeRead(browserStorage(), LAST_KEY);

/** The coordinator shown last in this window; in a new window, in this browser. */
export const windowChoice = (): string | undefined => safeRead(windowStorage(), WINDOW_KEY) ?? lastShown();

/** Coordinators created in this window that no snapshot has listed yet: their address is not an unknown
 * one. Module state, since the router may mount the desk afresh for each address. */
export const createdHere = new Set<string>();
