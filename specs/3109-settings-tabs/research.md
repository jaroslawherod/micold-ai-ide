# Research: Settings with Real Tabs, Loaded When Opened

**R1. Hidden panels stay mounted.** Opened panels are kept with `display: none`. It keeps unsaved text, saves under way
and loaded data without touching about 15 components, and takes the panel out of view, focus order and the
accessibility tree at once. Rejected: unmounting and keeping text in `src/platform/drafts.ts` (every field of every
section would change, and secrets would live in a store); mounting all and hiding (nothing is lazy); React
`<Activity>` (it runs effect clean-ups when hidden, which drops reads under way in the present components).

**R2. The address is the only selection.** The page derives the selected tab from `section`. Rejected: today's second
copy in state, which exists to follow the scroll and can disagree with the address.

**R3. Scroll offset.** Each panel is its own scroller. Engines are not relied on to keep the offset of an element under
`display: none`, so the panel remembers its last offset while shown and restores it in a layout effect; scroll events
that come while it is hidden are ignored. Rejected: one shared scroller (every switch would have to save, restore and
wait for height).

**R4. The panel is a tab stop.** `tabIndex={0}` on the scroller: Users for an operator has nothing to focus, and Firefox
makes a scroller a stop by itself while others do not. One rule gives the same order everywhere. The app's other
scrolling regions do this already (`desk-side`, `desk-view`).

**R5. Manual activation.** Arrow keys move focus, Enter or Space opens (spec, Assumptions). The focused tab is the tab
stop while focus is in the row; otherwise Tab from an unselected tab could land on the selected one instead of leaving.
react-native-web presses an element that is not a button on Enter only, to our knowledge, so Space is handled
explicitly; `settings-tabs.spec.ts` proves both keys, once each. Rejected: automatic activation, and Paper's
`SegmentedButtons` or a tab library (new look, new dependency).

**R6. One read hook.** A dozen hand-written "load on mount" effects need the same three additions (indicator, reason,
ask again). `useRead` holds them once. Rejected: a query library (a dependency and a cache for one page); adding the
three to each effect (duplication, which `mise run duplication` budgets). `useKeptRequest` is for a card's save, not a
read. Exceptions that keep their own effect: the project list (save numbering and polling), the worker settings
(paging) and the per-daemon map of daemon settings. Held tokens: today every error reads as "this daemon keeps its own
token"; with a timeout that is a guess, and the own-token form then fails on the same daemon. Only a `refused` answer
keeps that meaning.

**R7. Who sees Users.** The role the client already follows (`useCallerRole`), not a successful `listUsers`. The
orchestrator still refuses the list, and the section still shows a refusal it gets. In the mock, `setRole` drives the
page and `setOwner` the refusal; tests of a non-owner set both.

**R8. Unknown role and a failed connection.** Today `ConnectionBanner` (root layout) already shows connecting,
reconnecting and "Cannot reach the orchestrator" with Retry above Settings. It is reused: the page only drops its
indicator while the state is `offline`. A role known before the connection dropped stays known, so the tabs stay.

**R9. Real path.** `e2e-desk-browser.mjs` already opens Settings on the kind stack, so the lazy load is checked there
over the real socket. Rejected: a second harness beside `worker_tuning_e2e.rs` for a change with no server part.

**R10. The offer read's failure is shown.** `useNoDaemon` answers `null` for "daemon there", "no snapshot",
"disconnected" and "not yet known", and a failing `listProvisioners` stays in the last forever. Integrations therefore
reads pending and failure apart. Rejected: an indicator on `null` (spins forever), and a timeout (a guess about how
long an orchestrator takes).

**R11. The look against the mockup.** The mockup's Settings boards show a three-column card grid; one section at a
time follows from the user's request in #3109. The tab row keeps `body`/`bodyStrong`, which the mockup's weight 600
supports, against `labelMedium` in the type table. Rejected: changing the row's type in a change about behaviour.
