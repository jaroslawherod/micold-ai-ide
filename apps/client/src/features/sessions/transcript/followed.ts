// What each shown transcript holds, for the parts beside it (#3524): a second follow of one session would be a
// second stream, so the view that follows it says what it has.
import type { ContentEntry } from "@micold/protocol";
import { create } from "zustand";
import type { TranscriptConnection } from "./stream";

export interface Followed {
  connection: TranscriptConnection;
  entries: readonly ContentEntry[];
}

export const useFollowed = create<{ bySession: Record<string, Followed> }>()(() => ({ bySession: {} }));

export function publishEntries(session: string, connection: TranscriptConnection, entries: readonly ContentEntry[]): void {
  useFollowed.setState((s) => ({ bySession: { ...s.bySession, [session]: { connection, entries } } }));
}

export function withdrawEntries(session: string): void {
  useFollowed.setState((s) => {
    const bySession = { ...s.bySession };
    delete bySession[session];
    return { bySession };
  });
}
