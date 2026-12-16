# Feature Specification: Collapse the auto-compact summary in the structured view

**Feature Branch**: `feat/2631_structured-view-shows-the-auto-compact-summary-as`

**Created**: 2026-12-16

**Status**: Draft

**Input**: User description: "Structured view shows the auto-compact summary as a user message; collapse it" (issue #2631)

## In short

When a conversation outgrows the context window, Claude Code compacts it on its own and injects a
long summary that begins "This session is being continued from a previous conversation that ran
out of context. The summary below covers the earlier portion...". The structured view today can
show that summary as a message the owner typed. This feature shows it as a collapsed "Context
compacted" divider instead, which expands to the summary text, and keeps a user's own message that
merely quotes the header as a user message. Spec 943 (FR-004) already asks for a compaction marker
with the summary behind it; this spec closes the case where the automatic compaction still reaches
the view as a user turn.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An auto-compacted session shows a divider, not a user message (Priority: P1)

An owner reads a long-running session (for example an orchestrator bot with heartbeats) that the
CLI compacted on its own. Where the compaction happened the owner sees one collapsed "Context
compacted" divider, not a long message that looks typed by them.

**Why this priority**: It is the defect: a machine-written summary is attributed to the owner and
floods the view.

**Independent Test**: Feed the structured view a session whose events hold an automatic compaction
followed by its summary, and check the view holds a collapsed divider and no user entry carrying
the summary text.

**Acceptance Scenarios**:

1. **Given** a session in which the CLI compacted the conversation automatically, **When** the
   structured view shows it, **Then** a collapsed "Context compacted" divider marks the point and
   no user message holds the summary text.
2. **Given** the same session reopened from its saved history, **When** the view is rebuilt,
   **Then** it shows the same divider and no user message holding the summary.
3. **Given** the session is live and the compaction happens while the owner watches, **When** the
   summary arrives, **Then** it lands behind the divider and never flashes as a user message.

---

### User Story 2 - Expanding the divider shows the summary (Priority: P1)

The owner wants to read what the CLI kept of the earlier conversation.

**Why this priority**: A collapsed divider that hides the summary for good would trade one defect
for another.

**Independent Test**: Expand the divider of an auto-compacted session and check the summary text
is shown in full; collapse it and check the text is hidden again.

**Acceptance Scenarios**:

1. **Given** a collapsed "Context compacted" divider, **When** the owner expands it, **Then** the
   whole summary text is shown.
2. **Given** an expanded divider, **When** the owner collapses it, **Then** the summary is hidden
   and the divider stays.
3. **Given** a collapsed divider with keyboard focus, **When** the owner presses Enter or Space,
   **Then** it expands, and assistive technology is told it is expanded; pressing again collapses
   it and announces collapsed (FR-008).
4. **Given** a session that compacted twice, **When** the view shows it, **Then** there are two
   dividers, each expanding to its own summary (FR-006).
5. **Given** a compaction whose summary never arrived, **When** the view shows it, **Then** the
   divider shows with nothing to expand and no error (FR-007).
6. **Given** the owner sends `/compact`, **When** the CLI compacts, **Then** the marker and summary
   appear as spec 943 FR-004 says (FR-009).

---

### User Story 3 - A user quoting the header stays a user message (Priority: P1)

An owner pastes or types a message that contains the summary's opening sentence, for example when
discussing the feature, with no compaction before it.

**Why this priority**: Recognizing the summary by its text alone must not swallow a real user
message.

**Independent Test**: Send a user message that begins with the header text in a session with no
compaction, and check it renders as a user message.

**Acceptance Scenarios**:

1. **Given** a session with no compaction, **When** the owner sends a message that quotes the
   header text, **Then** it is shown as a user message.
2. **Given** a session that compacted earlier and a later user message that quotes the header,
   **When** the view shows it, **Then** the later message is shown as a user message and only the
   summary of that compaction is behind a divider.
3. **Given** a compaction whose summary never arrived, **When** the owner sends a message from the
   composer that quotes the header, **Then** it is shown as a user message.
4. **Given** a compaction event that does not identify the summary message, **When** the next user
   message carries the header text, **Then** it is shown behind the divider.

### Edge Cases

- A compaction whose summary never arrives (stream cut, session ended): the divider shows with no
  summary to expand, and nothing else changes.
- Two or more compactions in one session: each has its own divider and its own summary.
- A summary that is very long or holds markdown or code blocks: it stays inside the expanded
  divider and does not change the layout outside it.
- A compaction the owner asked for with `/compact` keeps working as spec 943 FR-004 says.
- Two clients show the same session (Principle II): both show the same divider and the same
  expanded content on their own; expanding in one does not expand in the other.
- Web client (Principle VI): the divider and its expand control behave the same in the project's supported
  browsers, by keyboard and by pointer.
- Empty or whitespace-only summary: the divider shows with nothing to expand.
- A session resumed after a compaction: the summary is behind the divider, not at the top as a
  user turn. When the saved history holds a summary with no compaction event before it, the
  CLI's own flag on the summary message counts as the event (FR-004); the plan checks which
  flags the saved history carries.
- Two sessions compact at the same time: each view shows only its own divider and summary.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The structured view MUST show a compaction the CLI did on its own as a collapsed
  divider labelled "Context compacted", in the place of the compaction.
- **FR-002**: The compaction's summary MUST NOT appear as a user turn, live or in a view rebuilt
  from saved history.
- **FR-003**: The divider MUST expand to show the whole summary text, and collapse again.
- **FR-004**: The view MUST recognize the summary from the CLI's compaction event first. When that
  event does not identify the summary message, the view MUST recognize it from the summary's
  header text, but only for the next user-role message after the compaction event; a message carrying
  the CLI's summary flag is a summary without needing the header text. A message the owner sent from the composer is never taken as a summary.
- **FR-005**: A user message that quotes the header text MUST be shown as a user message when no
  compaction event precedes it, when the compaction it follows already has its summary, and when
  the compaction's summary never arrived and the owner sent it from the composer.
- **FR-006**: A session with several compactions MUST show one divider and one summary for each.
- **FR-007**: A compaction with a missing, empty or whitespace-only summary MUST show the divider alone, with no error.
- **FR-008**: The divider MUST be reachable and operable by keyboard and announce its expanded or
  collapsed state to assistive technology.
- **FR-009**: A manual `/compact` MUST keep the behaviour spec 943 FR-004 gives it.

### Key Entities

- **Compaction marker**: the point in the conversation where the CLI shortened it; has a trigger
  (automatic or manual) and, once it arrives, a summary.
- **Compaction summary**: the CLI-written text that stands in for the earlier conversation; it is
  never a user's words.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a session that auto-compacts, 0 user messages in the structured view hold the
  summary text, live and after reopening.
- **SC-002**: Each auto-compaction shows exactly 1 divider, collapsed by default, and expanding it
  shows 100% of the summary text.
- **SC-003**: A user message quoting the header text with no compaction before it is shown as a
  user message in 100% of cases.
- **SC-004**: The view of a session that did not compact is unchanged.

## Assumptions

- The CLI marks an automatic compaction with a compaction event (the same one a manual `/compact`
  produces) and writes the summary as the next message; the plan confirms the exact shape of the
  automatic case against a real transcript, including how the saved history records it.
- Spec 943 (the divider, its summary slot and manual `/compact`) is reused, not rebuilt.
- Detection by header text is a fallback only; the exact header wording is taken from the CLI's
  current output.

## Out of Scope

- Changing what the CLI compacts or how it words the summary.
- Compaction display in the terminal (non-structured) view.
- Searching inside summaries, or editing them.
- Showing token counts before and after the compaction beyond what spec 943 already shows.
