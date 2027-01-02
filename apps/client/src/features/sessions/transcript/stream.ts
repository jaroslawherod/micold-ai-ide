// A structured session's transcript as the view holds it (#2061 T051, contracts/structured-ws.md).
// Pure: the history on open replaces what is held (a new relay numbers from 1 again), live entries
// append in `seq` order with repeats dropped, and a reset asks the view to open again. Permission
// prompts (#2061 T057) are held with their resolution once one arrives; the open's list replaces them.
import type { ApiErrorCode, ContentEntry, EarlierEntries, PermissionPrompt, PermissionResolution, ReportedModel, SessionCommand, SessionInputView, TranscriptEvent } from "@micold/protocol";

/** A permission prompt as shown: pending while `resolution` is null. */
export interface HeldPrompt {
  prompt: PermissionPrompt;
  resolution: PermissionResolution | null;
}

export type TranscriptConnection = "opening" | "live" | "disconnected" | "refused" | "closed";

export interface TranscriptState {
  entries: ContentEntry[];
  /** What the open left out before `entries` (#3522); null when it left out nothing. */
  earlier: EarlierEntries | null;
  connection: TranscriptConnection;
  /** The refusal, while `connection` is `refused`. */
  refused: { code: ApiErrorCode; reason?: string } | null;
  /** Live entries that arrived before the history: the relay may push before the open is answered. */
  early: ContentEntry[];
  /** Permission prompts, oldest first. */
  prompts: HeldPrompt[];
  /** Prompt pushes that arrived before the history, applied over its list. */
  earlyPrompts: HeldPrompt[];
  /** Resolutions that arrived before the history, applied after `earlyPrompts`. */
  earlyResolutions: { id: number; resolution: PermissionResolution }[];
  /** The models the agent reported it accepts (#1737); empty until it has. */
  models: ReportedModel[];
  /** The full id of the model the session runs, as the agent reported it. */
  resolvedModel: string | undefined;
  /** A model push that arrived before the history: newer than it, so it wins. */
  earlyModels: { models: ReportedModel[]; resolvedModel: string | undefined } | null;
  /** The turn, the hold and the waiting messages (#3001); `null` is unknown, which is not empty. */
  input: SessionInputView | null;
  /** The number of the open `input` belongs to; a push of another one is late and dropped. */
  stream: number | null;
  /** The newest push of each number that arrived before the history. */
  earlyInputs: { stream: number; input: SessionInputView }[];
  /** The session's own command list (#2351); null while it has reported none, and the menu shows its
   * fixed list. Kept over a reset and a disconnect. */
  commands: CommandsAt | null;
  /** The newest command push that arrived before the history. */
  earlyCommands: CommandsAt | null;
}

/** A command list and the daemon event `seq` it was built from, which orders one against another. */
export interface CommandsAt {
  seq: number;
  list: SessionCommand[];
}

/** `next` when it is newer than what is held. */
const newer = (held: CommandsAt | null, next: CommandsAt | null): CommandsAt | null => (next && (!held || next.seq > held.seq) ? next : held);

/** What an open without an input says: the agent does not run and nothing waits. */
export const NO_INPUT: SessionInputView = { turn: { phase: "not_running" }, hold: false, queue: [] };

export interface TranscriptStep {
  state: TranscriptState;
  /** Send `open_transcript` again. */
  reopen: boolean;
}

export function initialTranscript(): TranscriptState {
  return { entries: [], earlier: null, connection: "opening", refused: null, early: [], prompts: [], earlyPrompts: [], earlyResolutions: [], models: [], resolvedModel: undefined, earlyModels: null, input: null, stream: null, earlyInputs: [], commands: null, earlyCommands: null };
}

/** At most this many live entries are held while the history is awaited. */
const MAX_EARLY = 1000;
/** How many opens' early inputs are held: more than are ever on the way at once. */
const MAX_EARLY_INPUTS = 8;

const bySeq = (a: ContentEntry, b: ContentEntry) => a.seq - b.seq;

/** `entries` with the new ones whose `seq` is not held yet, in `seq` order. */
function merge(held: ContentEntry[], fresh: ContentEntry[]): ContentEntry[] {
  const seen = new Set(held.map((e) => e.seq));
  const added = fresh.filter((e) => !seen.has(e.seq) && (seen.add(e.seq), true));
  return added.length === 0 ? held : [...held, ...added].sort(bySeq);
}

/** The history with the early entries that continue it: ones that do not follow on from its last
 * `seq` without a hole are left over from an earlier relay and dropped. */
function withEarly(history: ContentEntry[], early: ContentEntry[]): ContentEntry[] {
  let entries = history;
  for (const e of [...early].sort(bySeq)) {
    const last = entries.at(-1)?.seq ?? 0;
    if (e.seq <= last + 1) entries = merge(entries, [e]);
  }
  return entries;
}

/** `held` with `prompt` added, unless one with its id is held. */
function withPrompt(held: HeldPrompt[], prompt: PermissionPrompt): HeldPrompt[] {
  return held.some((h) => h.prompt.id === prompt.id) ? held : [...held, { prompt, resolution: null }];
}

/** `held` with prompt `id` resolved; `null` when it is not held. */
function resolved(held: HeldPrompt[], id: number, resolution: PermissionResolution): HeldPrompt[] | null {
  if (!held.some((h) => h.prompt.id === id)) return null;
  return held.map((h) => (h.prompt.id === id ? { ...h, resolution } : h));
}

/** The open's pending prompts with the pushes that came before it applied over them. */
function withEarlyPrompts(opened: PermissionPrompt[], state: TranscriptState): HeldPrompt[] {
  let held = opened.map((prompt): HeldPrompt => ({ prompt, resolution: null }));
  for (const e of state.earlyPrompts) held = withPrompt(held, e.prompt);
  for (const r of state.earlyResolutions) held = resolved(held, r.id, r.resolution) ?? held;
  return held;
}

export function onTranscriptEvent(state: TranscriptState, event: TranscriptEvent): TranscriptStep {
  const step = (next: TranscriptState, reopen = false): TranscriptStep => ({ state: next, reopen });
  if (state.connection === "closed") return step(state);
  switch (event.type) {
    case "opened":
      return step({
        entries: withEarly(merge([], event.entries), state.early),
        earlier: event.earlier ?? null,
        connection: "live",
        refused: null,
        early: [],
        prompts: withEarlyPrompts(event.prompts ?? [], state),
        earlyPrompts: [],
        earlyResolutions: [],
        models: state.earlyModels?.models ?? event.models ?? [],
        resolvedModel: state.earlyModels ? state.earlyModels.resolvedModel : event.resolvedModel,
        earlyModels: null,
        input: state.earlyInputs.find((e) => e.stream === event.stream)?.input ?? event.input ?? NO_INPUT,
        stream: event.stream ?? null,
        earlyInputs: [],
        // The open's own list replaces what is held, whatever its `seq`: a restarted daemon numbers anew.
        commands: newer(event.commands && event.commandsSeq !== undefined ? { seq: event.commandsSeq, list: event.commands } : null, state.earlyCommands),
        earlyCommands: null,
      });
    case "commands": {
      const push = { seq: event.seq, list: event.commands };
      if (state.connection === "opening") return step({ ...state, earlyCommands: newer(state.earlyCommands, push) });
      if (state.connection !== "live") return step(state);
      const commands = newer(state.commands, push);
      return step(commands === state.commands ? state : { ...state, commands });
    }
    case "input": {
      const push = { stream: event.stream, input: event.input };
      if (state.connection === "opening") return step({ ...state, earlyInputs: [...state.earlyInputs.filter((e) => e.stream !== push.stream), push].slice(-MAX_EARLY_INPUTS) });
      if (state.connection !== "live" || push.stream !== state.stream) return step(state);
      return step({ ...state, input: push.input });
    }
    case "models":
      if (state.connection === "opening") return step({ ...state, earlyModels: { models: event.models, resolvedModel: event.resolvedModel } });
      if (state.connection !== "live") return step(state);
      return step({ ...state, models: event.models, resolvedModel: event.resolvedModel });
    case "permission_requested":
      if (state.connection === "opening") return step({ ...state, earlyPrompts: withPrompt(state.earlyPrompts, event.prompt).slice(0, MAX_EARLY) });
      if (state.connection !== "live") return step(state);
      return step({ ...state, prompts: withPrompt(state.prompts, event.prompt) });
    case "permission_resolved": {
      if (state.connection === "opening") {
        return step({ ...state, earlyResolutions: [...state.earlyResolutions, { id: event.prompt, resolution: event.resolution }].slice(-MAX_EARLY) });
      }
      if (state.connection !== "live") return step(state);
      const prompts = resolved(state.prompts, event.prompt, event.resolution);
      return step(prompts ? { ...state, prompts } : state);
    }
    case "entries":
      // Past the cap the oldest are kept: they are the ones that continue the history.
      if (state.connection === "opening") return step({ ...state, early: [...state.early, ...event.entries].slice(0, MAX_EARLY) });
      if (state.connection !== "live") return step(state);
      return step({ ...state, entries: merge(state.entries, event.entries) });
    case "reset":
      return step({ ...initialTranscript(), commands: state.commands }, true);
    case "refused":
      return step({ ...state, connection: "refused", refused: event.reason === undefined ? { code: event.code } : { code: event.code, reason: event.reason }, early: [] });
    case "closed":
      return step({ ...state, connection: "closed" });
    case "disconnected":
      return step({ ...state, connection: "disconnected" });
  }
}

/** Open again after a loss; the entries stay shown until the history replaces them. */
export function reopenTranscript(state: TranscriptState): TranscriptState {
  return { ...state, connection: "opening", refused: null, early: [], earlyPrompts: [], earlyResolutions: [], earlyModels: null, stream: null, earlyInputs: [], earlyCommands: null };
}
