// A location's latest setup run as the view holds it (#2061 M6a2, contracts/setup-ws.md). Pure: the
// opening state replaces what is held, a change of run starts its output again, a batch continues the
// lines held (a repeat is dropped, a hole means lines were dropped), and a long output keeps its tail.
import type { ApiErrorCode, SetupEvent, SetupRun } from "@micold/protocol";

export type SetupConnection = "opening" | "live" | "disconnected" | "refused";

export interface SetupView {
  run: SetupRun | null;
  /** The output lines held, from index `first` of the run's output. */
  lines: string[];
  first: number;
  /** The daemon no longer keeps this many of the run's earliest lines, or lines were lost between batches. */
  dropped: boolean;
  connection: SetupConnection;
  refused: { code: ApiErrorCode; reason?: string } | null;
}

/** At most this many lines are held; older ones go. */
export const MAX_LINES = 2000;

export function initialSetup(): SetupView {
  return {
    run: null,
    lines: [],
    first: 0,
    dropped: false,
    connection: "opening",
    refused: null,
  };
}

function tail(view: SetupView): SetupView {
  const extra = view.lines.length - MAX_LINES;
  return extra > 0
    ? {
        ...view,
        lines: view.lines.slice(extra),
        first: view.first + extra,
        dropped: true,
      }
    : view;
}

export function onSetupEvent(view: SetupView, event: SetupEvent): SetupView {
  switch (event.type) {
    case "opened":
      return tail({
        run: event.run,
        lines: event.lines,
        first: event.firstLine,
        dropped: event.dropped > 0,
        connection: "live",
        refused: null,
      });
    case "changed": {
      // Another run's output starts again from its first line.
      const same = event.run !== null && event.run.id === view.run?.id;
      return same
        ? { ...view, run: event.run }
        : { ...view, run: event.run, lines: [], first: 0, dropped: false };
    }
    case "output": {
      const reset = view.run !== null && event.run !== view.run.id;
      const held = reset
        ? { ...view, lines: [], first: 0, dropped: false }
        : view;
      const end = held.first + held.lines.length;
      if (event.firstLine > end)
        return tail({
          ...held,
          lines: event.lines,
          first: event.firstLine,
          dropped: true,
        });
      return tail({
        ...held,
        lines: [...held.lines, ...event.lines.slice(end - event.firstLine)],
        dropped: held.dropped || event.dropped > 0,
      });
    }
    case "refused":
      return {
        ...view,
        connection: "refused",
        refused: {
          code: event.code,
          ...(event.reason ? { reason: event.reason } : {}),
        },
      };
    case "disconnected":
      return { ...view, connection: "disconnected" };
    default: {
      const never: never = event;
      return never;
    }
  }
}

/** The failed runs a reader has seen; `null` until its follow first went live. */
export type SeenFailures = ReadonlySet<number> | null;

/**
 * The failed run to notify of (#2061 T218), and what is seen after `view`: a run that had already
 * failed when the follow first went live is not news, and each failed run is told once.
 */
export function newFailure(seen: SeenFailures, view: SetupView): { seen: SeenFailures; failed: SetupRun | null } {
  if (view.connection !== "live") return { seen, failed: null };
  const run = view.run;
  if (seen === null) return { seen: new Set(run?.state === "failed" ? [run.id] : []), failed: null };
  if (run?.state !== "failed" || seen.has(run.id)) return { seen, failed: null };
  return { seen: new Set([...seen, run.id]), failed: run };
}
