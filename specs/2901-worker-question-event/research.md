# Research: a worker's closing question

## R1. Where the question is found

**Decision**: in the daemon, at the CLI's `result`, by a pure function in `micold-core`.
**Why**: the `result` line carries the closing text and says whether the turn failed; the daemon knows whether it was interrupted and holds the secrets to mask. Only the question crosses the link. The daemon's `sessions` runs it, in the input driver, as `platform` may not import a domain anew (constitution, IX).
**Rejected**: the orchestrator reads the worker's output at each turn end (one more request per turn end, and it cannot tell an interrupted or failed turn); a `Stop` hook with `last_assistant_message` (structured sessions ignore the stop hook, and it names no interrupt).

## R2. How it reaches the orchestrator

**Decision**: a live field of `SessionSummary`, kept while the session stands at that turn end.
**Why**: the supervisor already gets the summary at each change and every 5 s, so a failed look is repeated and an orchestrator that was down still sees it. A daemon restart loses it, which the spec accepts.
**Rejected**: a message of its own from the daemon: needs an acknowledgement and a resend for the same result. Storing it in the catalog: the spec does not ask for it.

## R3. What identifies a turn end

**Decision**: the time of the `result`, in Unix seconds, kept beside the question.
**Why**: `state_since` does not move when a turn that the CLI began itself starts and ends without a change of the activity, so two questions could share it. The daemon keeps the time, so a restarted orchestrator builds the same request id and the message store holds the event once.
**Accepted**: two turn ends in one second are one. A turn needs an answer of the model, which takes longer; the existing spells have the same limit.
**Rejected**: `state_since`, for the reason above; the turn's number, which starts again with each process.

## R4. "Nothing was sent since" and "no question was open"

**Decision**: compare the times of the stored messages with the turn end, once, and keep the result.
**Why**: an answer given before the first look would else make an open question look like none (FR-006). An answer is a message to the worker, so one comparison covers it. Input that is typed starts a turn, which clears the question in the daemon.
**Clocks**: the turn end is the daemon's time, messages have the orchestrator's. When the daemon's is ahead, the first look bounds it, as for the existing spells. When it is behind by more than the length of the turn, the message that started the turn looks newer than its end: no question event, and the idle notice comes as today. A message in the very second of the turn end counts as before it: at worst one needless event.
**Rejected**: the 30 s window of the idle notice: it would drop or delay a question at the end of a short turn, against FR-010.

## R5. Markdown

**Decision**: a small line splitter for paragraphs, lists and code.
**Why**: FR-002 needs three kinds of blocks and inline code. The workspace has no markdown parser.
**Rejected**: a new dependency (`pulldown-cmark`) for this one function; a look at the last line only, which misses choices, code and "Should I merge? I recommend yes."

## R6. Nested lists

**Decision**: the last item is the last one of the outer list, with all that is nested in it.
**Why**: "2. Which store?" with its options nested below asks the question in the last item; the option alone does not.
**Rejected**: the last marker line at any depth.

## R7. What a cut keeps

**Decision**: the end of the last question always; of the rest, as much before it as fits and up to half of the room after it.
**Why**: the choices after a question are needed to answer it. A limit in `char`s bounds the body: escaped as JSON it has at most 12,000 bytes for the text, below the 16 KiB at which a body is clipped and would no longer be JSON.
**Rejected**: the end of the text alone, which can lose the question to a long code block; the start alone, which can lose it to a long paragraph.

## R8. Where the event is raised

**Decision**: a step at the start of `UnitSupervisor::spell`, not a fourth kind of `Spell`.
**Why**: it shares the row, the messages, `tell` and the outbox, and it decides whether the idle notice follows. A `Spell` waits 30 s, is held back by a running agent and needs an unfinished task; each would need an exception.
**Rejected**: the idle notice with the question in it: the acceptance asks for a distinct event, and it comes in two phases only.

## R9. The words of the worker

**Decision**: a field `question` of the body, beside `cause` and `next`, which are the runtime's.
**Why**: the coordinator can tell what the worker wrote from what the runtime says (FR-003).
**Rejected**: the question in the subject: it is limited to 200 bytes and reads as the runtime's words.

## R10. A turn that the CLI began itself

**Decision**: the question of the turn before stays until that turn uses a tool or ends.
**Why**: the daemon learns of such a turn only by a tool's hook or its `result`. The event can then come during it only when no look succeeded since the question, as in an outage of the store, and the question is still unanswered.
**Rejected**: clearing the question at the first output outside a known turn: each event of the CLI would have to reach the state lock, and what is no turn (a notice, a late line) would drop a question for good.
