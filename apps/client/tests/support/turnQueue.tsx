// A structured session's view whose transcript events and queue requests the test scripts (#3001).
import React from "react";
import { act } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type CallerRole, type HandedView, type QueuedView, type SessionInputView, type TranscriptEvent, type TurnView } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../src/features/sessions/transcript/TranscriptView";
import { renderWithApi } from "./renderWithApi";

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

export const waits = (id: number, text: string, ...names: string[]): QueuedView => ({ id, text, pictures: names.map((name) => ({ name, size: 3 })) });
export const busy = (stop: "none" | "asked" | "overdue" = "none", turn = 7): TurnView => ({ phase: "busy", turn, stop });
export const IDLE: TurnView = { phase: "idle" };
export const input = (turn: TurnView, hold = false, ...queue: QueuedView[]): SessionInputView => ({ turn, hold, queue });

/** The same with these messages handed over; without this the daemon knows no Send now (#3218). */
export const handing = (view: SessionInputView, ...handed: HandedView[]): SessionInputView => ({ ...view, handed });
export const goes = (id: number, text: string, when: HandedView["when"] = "next_pause", ...names: string[]): HandedView => ({ ...waits(id, text, ...names), when });

/** The same of a daemon that knows Interrupt and send now too (#3218). */
export const interrupting = (view: SessionInputView, ...handed: HandedView[]): SessionInputView => ({ ...handing(view, ...handed), interrupt_and_send: true });

/** One settled answer of a scripted request: it resolves, or is refused with this error. */
interface Pending {
  resolve(value?: unknown): Promise<void>;
  reject(error: ApiError): Promise<void>;
}

export function scriptedQueue(role: CallerRole = "owner", { coordinator = false } = {}) {
  const mock = createMockApi();
  mock.control.setRole(role);
  let opens = 0;
  const listeners = new Set<(e: TranscriptEvent) => void>();
  mock.api.orchestrator.openTranscript = () => {
    opens++;
    // As the relay: a handle opened later takes the place of the one before it.
    let own: ((e: TranscriptEvent) => void) | null = null;
    return {
      close: () => void (own && listeners.delete(own)),
      onEvent: (cb) => {
        own = cb;
        listeners.add(cb);
        return () => listeners.delete(cb);
      },
    };
  };
  const calls: [string, ...unknown[]][] = [];
  const pending: Pending[] = [];
  const ask = (name: string) => (r: { session: string }, ...args: unknown[]) => {
    calls.push([name, r.session, ...args]);
    return new Promise<never>((resolve, reject) => {
      pending.push({ resolve: (v) => act(async () => resolve(v as never)), reject: (e) => act(async () => reject(e)) });
    });
  };
  for (const name of ["stopTurn", "stopSession", "editQueued", "removeQueued", "takeQueued", "releaseQueue", "sendNow", "interruptAndSend", "readPermissionInput"] as const) mock.api.orchestrator[name] = ask(name) as never;
  const send = (e: TranscriptEvent) => act(async () => [...listeners].forEach((cb) => cb(e)));
  let stream = 0;
  return {
    mock,
    calls,
    pending,
    /** How many times the view asked for a transcript. */
    opens: () => opens,
    send,
    /** Opens (again) with this input. */
    opened: (view: SessionInputView | undefined, rest: Partial<Extract<TranscriptEvent, { type: "opened" }>> = {}) => send({ type: "opened", entries: [], stream: ++stream, ...(view ? { input: view } : {}), ...rest }),
    push: (view: SessionInputView) => send({ type: "input", stream, input: view }),
    show: async (session = "s9") => {
      const { view } = renderWithApi(<TranscriptView daemon={ref.daemon} project={ref.project} sessionId={sessionId(session)} {...(coordinator ? { coordinator: "alpha" } : {})} />, mock);
      const shown = await view;
      await act(async () => {});
      return shown;
    },
  };
}
export const refused = (reason: string) => new ApiError("refused", reason);
