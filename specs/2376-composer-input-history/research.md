# Research: composer input history

## R1. Which transcript entries are the history, and does `/compact` survive a reload

**Decision**: an entry is in the history when `role` is `user`, `kind` is `text`, `truncated` and
`parent_tool_use_id` are not set, the text is not blank, and it starts with none of the prefixes in the
spec's *Terms*. Equal neighbours then count as one.

**`/compact` (US3-5 against FR-002)**: no conflict. The daemon notes each message it writes to the CLI
as `StructuredEvent::UserSent { text }`, exactly as sent, and saves it
(`crates/micold-daemon/src/structured.rs` `write_user_message`; `micold-core/src/structured/saved.rs`).
`client_api/content.rs` `entries` turns the note into a plain user text entry, live and on open. So the
transcript holds `/compact` itself. A `<command-name>` line is a separate one the CLI writes, and
leaving it out loses nothing. Existing tests: `micold-daemon/tests/structured_commands.rs` (four
commands, `/compact` among them, noted as typed), `structured_input_saved.rs` (a sent message after a
restart), `client_api/content.rs` (`UserSent` to entry).

**The exception**: when the daemon has no saved history for a session (`state.rs` `recorded_history`: a
conversation adopted from the CLI, or one whose saved file is missing), it reads the CLI's own record,
where a command exists only as a `<command-name>` line. Commands from before that point are then not in
the history, as *Terms* says; ordinary prompts are. A page reload or a daemon restart does not lead there.

A command chosen from the list is sent as `/compact ` with a trailing space, and is recalled so.

**Rejected**: rebuilding a command from `<command-name>` lines (*Terms* excludes them, and it would gain
only the exception above); a mark on the
wire for who wrote an entry (the spec rules out a server change).

## R2. A message just sent, before the transcript shows it (FR-003)

**Decision**: keep "own sends" in the composer: text, plus the newest entry held when Send was pressed
(`after`). An own send is added when Send is pressed and removed again if the prompt is refused. It is
settled, and dropped, by the first entry with the same text and a higher `seq` than `after`. Own sends
settle oldest first, and one entry settles one own send: every later own send with the same text gets
that entry as its `after`. So `x`, `y`, `x` sent while a turn runs, all with the same `after`, stay three
messages while their entries arrive one by one or together.

`after` is a reference: once a reopen has replaced the entries, or the entry was evicted, it is no longer
in the list and the search covers all of them, since `seq` starts again from 1. Texts that FR-002 would
leave out (over 64 KiB in UTF-8, `MAX_ENTRY_TEXT`, or with a listed prefix) are never added.

Adding at Send, not at acceptance, matters because the entry may arrive before the answer: the own send
is then already there to be settled, and an entry cannot be taken for a later one. Until the answer
nothing can read it, as the arrows are off while a message is being sent (FR-010). Settling runs in an
effect whenever entries change, not only on a key press: otherwise an entry evicted later would leave its
own send behind as "newest" for good.

An accepted prompt's entry may also never come: one queued behind a running turn is lost when the agent's
process exits. So when an entry settles an own send, the older ones still waiting are placed before that
entry (`before`), and US1-3 holds for every later message. They stay recallable, and move to their own entry if it
comes after all. A reopen that replaces the `before` entry removes them: their place is then unknown, and
the transcript just read shows what was delivered.
One is also removed at the next entry when a later own send has the same text: otherwise the later send's
entry would settle the lost one, and the later send would stay behind as the newest.

**Accepted limit**: if the transcript is reopened before it shows a prompt just sent, and the same text was
sent earlier too, that prompt can be missing from the history until its entry arrives. So can a prompt
not shown yet while one sent after it is, once the transcript is reopened.

**Rejected**: adding at acceptance (an entry that came first has to be searched for afterwards, and may
already have settled another send); counting equal texts (eviction lowers the count); comparing with the last entry only
(another window's message may come between); an epoch in `stream.ts` (#2375 changes that file).

## R3. Is the caret on the first or last displayed line (FR-005, SC-003)

**Decision**: `platform/caretLines.ts` reads the caret from the textarea itself (the event's `target`),
as the React state can be one event old. Cheap answers come first: a line break before the caret means
not the first line, one after it means not the last; empty text is both. Otherwise it lays the text out
in a hidden `div` with the field's font, spacing, padding, direction and wrapping properties
(`white-space: pre-wrap`), as wide as the field without borders and scrollbar, and compares the tops of
characters. The copy holds the text followed by a zero-width space (U+200B): at the end of the text it
stands for the character after the caret, and its top marks the line of the end. At offset 0 there is no
character before the caret, so "before" is the character after it. **Up** steps when the character *after* the caret is on the line of the first one; **Down**
when the character *before* the caret is on the line of the end (the one after it, if the one before is
a line break). A caret at the start of the text is on the first line, one at the end on the last,
without measuring. The `div` is removed at once.

**Probe** (Chromium, 8 texts with wrapped words, a 70-character word, CJK, blank lines and trailing
breaks; 347 caret positions): the line agreed with the number of native Up presses, to the one extra
press Chromium may need to reach offset 0, at every position. 65 KB took 13 ms.

**A caret at a soft wrap** is one offset with two places: the end of a line and the start of the next.
**End**, a click, and a plain Up or Down that lands past the end of a line all lead to the former, and
the DOM does not tell. The rule above needs no knowledge of it: at a wrap, Up measures the lower line and
Down the upper one, so both leave the key to the browser. The caret then moves, and the next press is
measured afresh. The cost is one extra press there, which the spec records (*Edge Cases*, *Where a line
wraps*); the history never takes a key that had a line to move to.

**Probe of the rule** (Chromium): 1,928 presses that the rule gives to the history, over 41 field widths,
from set carets and after End, Up and Down (266 vertical moves landed on a wrap): none had a line left to
move to. From every offset of 9 texts, also after Home and End (2,298 runs), each press left to the browser
moved the caret, and the rule stepped after at most 7. Firefox and WebKit are not installed here; the e2e
spec repeats the case there.

**Without a DOM or layout** (native, jsdom) only line breaks count, with the `selection` state as caret.

**Rejected**: tracking which side the caret is on from the keys pressed (End, macOS Cmd+Right and Ctrl+E,
Up and Down by the column they came from; a click stays unknown); letting the browser move the caret and looking whether it did (engines differ on the outer
lines, which is the spec's *Browsers* edge case); comparing `scrollHeight` of the text up to the caret (a
word that wraps only as a whole gives the wrong line); a caret-position package (a dependency for about
40 lines).

## R4. Stepping on through a recalled message of several lines (FR-006)

**Decision**: a flag, `untouched`, set by each step onto a message and cleared by an edit or by a
selection report that is not the end of the text. The report can be later than the next key, so on web
the key press itself also reads the textarea: a selection that is not collapsed at the end of its value
clears the flag first. While the flag is set the caret's line is not looked at. The
draft is not a message: browsing is over once it is back, so there is no flag.

**Rejected**: testing "caret at the end" on each key press: a caret moved away and back would step, where
FR-006 says it moves.

## R5. When the history is fixed (FR-012)

**Decision**: the first Up copies the texts; the copy lasts until browsing ends. Positions cannot shift
and entries evicted meanwhile stay reachable.

**Rejected**: a live list with an offset from the newest: every arrival would shift it.

## R6. Shortcut sheet

**Decision**: two rows of scope `composer`, `Up` and `Down`, without `match`: the composer handles them,
as it does Enter. **Alt+Up/Alt+Down** (previous/next session) are unaffected: a modifier leaves the key
alone.

## R7. Open PRs that change `Composer.tsx`

#2375 changes the highlight state, `edit`'s highlight line, the slash-list branch and the last prop;
#2378 removes the `settings` state and two menu items. This feature keeps its logic in new files, adds
its prop after `connected`, adds its key branch between the slash list and `Enter`, and does not touch
the highlight or `stream.ts`. The one line sure to conflict is the `<Composer …>` element in
`TranscriptView.tsx`, by one attribute.
