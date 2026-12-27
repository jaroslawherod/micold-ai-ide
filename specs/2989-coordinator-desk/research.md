# Research: Coordinator Desk

**R1. Desk address.** Decision: reuse `/coordinator?id=`; `/` renders the desk and replaces itself
with that address. Rejected: a new `?coordinator=` on `/` (two addresses for one view, and
`openCoordinator` and notifications would change); selection in memory only (a reload would lose the
window's choice, FR-002).

**R2. All sessions.** Decision: `/sessions`, today's screen moved; old `/?session=` style addresses
redirect there. Rejected: keeping it on `/` behind a parameter (FR-001 wants the desk there, FR-013
an own address); a drawer or panel over the desk (the tree is itself the drawer).

**R3. Window's choice.** Decision: the address for the desk; `sessionStorage` for the way back from
`/sessions` and Settings; `localStorage` for a fresh visit to `/`. Rejected: module memory (lost on
reload); `localStorage` only (the other window's pick would win, US3 s4).

**R4. Coordinator list.** Decision: the `AppShell` drawer. Rejected: a new column (would copy resize,
collapse, modal drawer, focus and RTL handling).

**R5. Between phone and full width.** Decision: list plus one column, the right column's parts as on
a phone, tabs kept. Rejected: three columns from 600 px (the chat would be under 200 px); a right
drawer on demand (a waiting question would be hidden, SC-002 in spirit); stacking the whole right
column above the chat (pushes the composer away).

**R6. Views and the open worker.** Decision: `view=` and `worker=` in the address. Rejected: component
state, which today's page has for the open worker (the browser's Back would leave the desk or skip the
worker list, and a reload would lose the worker).

**R7. Mock against rules.** The mock's warning border, outlined buttons and coloured chip text become
`AppCard`'s border, `tonal` buttons and the existing chip; its two filled buttons become one primary.
The 260 px list uses the remembered drawer width; the 640 px chat keeps the transcript's width. The
"Started 2 tasks" card in the mock is illustrative: the transcript is unchanged.

**R8. Phone menu button.** Decision: the top bar's existing navigation icon; the desk header sits under
the bar. Rejected: a second menu button (two controls for one drawer); folding the name into the top
bar (no room beside "Go to", Settings and account at 390 px).

**R9. Real-path test.** Decision: one browser row on the kind local stack, which already runs the real
web image, orchestrator and coordinator pods. Rejected: the mock alone (Principle I requires the real
path per milestone); a new harness serving the web export against an in-process orchestrator (no
such harness exists, and sign-in and provisioning would need rebuilding).

**R10. State dot.** Decision: extract the glyph, word, tone and pulse of `StateIndicator` into
`StateMark`, used by both. Rejected: a separate `StateDot` (a second primitive for the same job);
passing coordinator states to `StateIndicator` (its type is the protocol's `SessionState`, and
coordinators have other states and words).

**R11. Narrow panes.** Decision: the desk caps the shown drawer width so that the pane keeps 360 px, the
width of a small phone, and leaves the remembered width alone. Rejected: showing the rail below a width
(the coordinator list would vanish without a press); a higher breakpoint for the phone layout (the
client has one breakpoint, 600).
