# Autopilot ledger — #2174 web-client-usability

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 2174 — issue #2174 "Web client: usability improvements from the layout review" (Q1–Q14, B1–B6), plus jaro 2026-12-05: "move language selection to settings"; plus jaro 2026-12-05: "I would also like to rebuild the layout abit to make more space and make it look like real material design" (User Story 11); labels: none (orchestrator added enhancement, flow:feature, in-progress)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2174
- **Worktree branch**: claude/project-thread-1bts5f
- **Started**: 2026-12-05
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2177 | design | merged (squash) | 3e9ec7c5b4d5a3cdee1eb3f0aa111ec5fdc00548 |
| #2181 | M1a | merged (squash) | 42c0670f72cbd53baabeeab6690a81e76221a900 |
| #2182 | M1b | merged (squash) | 2efb147395698ceff1b25a90e7341dd745ac2094 |
| #2183 | M2 | merged (squash) | aed38d81269c01b617537e1335d6be5daa5eccd1 |
| #2187 | M3a | merged (squash) | 5e93c69f2e366816d428ce2c7d01fb1ece282978 |
| #2188 | M3b | merged (squash) | 40c0eec1cab7992c37e46c042d6fba5b0258967c |
| #2189 | M4a | merged (squash) | 4e241b222a22875c719141fd404793a7bae7aa04 |
| #2193 | M4b | merged (squash) | a40d7223b63c8ad3d70f1de30f25963331cc1977 |
| close | close-out | open (number in the PR) | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1a | T001–T021 | full | Triage Overview with pressable cards and one needs-you rule; Escape on every dialog; New session defaults, search, filled Start | #2181 | merged 42c0670f7 |
| M1b | T022–T034 | full | Pinned composer with effort chip and send hint; framed terminal with placeholder and Paste in header; Changes opens on first file | #2182 | merged 2efb14739 |
| M2 | T035–T046 | full | `Location.parent_id` on the wire (protocol 104), set from a live parent worktree, gone when it is removed | #2183 | merged aed38d812 |
| M3a | T047–T073 | full | 48 px top app bar with account menu; Settings page with Appearance language and theme; sign-in card; colour-literal lint | #2187 | merged 5e93c69f2 |
| M3b | T074–T096 | full | MD3 drawer with FAB; phone levels with modal drawer; session back arrow and breadcrumb; icon buttons, overflow menus, tones | #2188 | merged 40c0eec1c |
| M4a | T097–T106 | full | Keyboard-navigable sidebar tree nested by parent, filter, project-row actions, Changes badge | #2189 | merged 4e241b222 |
| M4b | T107–T119 | full | Resizable drawer and navigation rail, remembered; shortcut sheet, Alt+N, shortcut tooltips | #2193 | merged a40d7223b |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Q2: rename the waiting state or count both? | Count both: needs you = waiting or attention-flagged, minus the open session | agent-resolved | spec.md#Assumptions A1; issue #2174 Q2 offers either |
| D2 | spec | Where does language selection live? | Settings › Appearance only | user | jaro 2026-12-05 in thread; spec.md FR-014 |
| D3 | spec | Add the MD3 layout rebuild to this feature? | Yes, as User Story 11 (P2), FR-038–FR-043, SC-011–SC-014 | user | jaro 2026-12-05 in thread; issue #2174 body |
| D4 | spec | Q7's 48 px top bar or MD3's 64 px top app bar? | 48 px (Q7 and "more space" both ask for it) | agent-resolved | spec.md A8 |
| D5 | spec | B5 "collapse": hide the sidebar or collapse to a rail? | MD3 navigation rail ≤ 80 px holding the icon-only FAB, the Overview destination and an expand control; filter, tree and Add project via expand (revised after spec review round 1, F2) | agent-resolved | spec.md US7 scenario 3, FR-026; MD3 drawer/rail pattern |
| D6 | spec | Below 600 px, which list level, and how is the tree reached? (review 1 F1) | List level is the Overview; the top app bar's navigation icon, now shown at every width, opens an MD3 modal navigation drawer holding the tree | agent-resolved | spec.md US2 scenario 4, FR-005, FR-007; MD3 modal drawer pattern for compact windows |
| D7 | spec | Drawer contents and where Settings lives (review 1 F2) | Drawer: New session FAB, Overview destination, filter, tree, Add project at the tree's end; Settings in the top app bar only | agent-resolved | spec.md FR-021, FR-026, US7 scenario 3 |
| D8 | clarify | Q1: nest worktrees under their parent (protocol change) or list flat? | Nest under parent: client API Location carries parent location id, orchestrator fills it from the daemon's worktree_parents link; unparented worktrees under `default` as root | user | jaro 2026-12-05 decision card; spec.md US6.8, FR-022, A2, Out of Scope |
| D9 | clarify | Q2: which key opens New session (Ctrl+N is browser-reserved)? | Alt+N (Option+N on macOS), matched on KeyboardEvent.code KeyN | user | jaro 2026-12-05 decision card; spec.md US10.3, FR-033 |
| D10 | clarify | Round 2: does Alt+N fire with other modifiers (AltGr = Ctrl+Alt)? | No: Alt alone, as isSessionStepKey requires | agent-resolved | apps/client/src/features/navigation/keys.ts; spec.md FR-033 |
| D11 | clarify | Round 2: missing or unknown parent id on the wire? | Optional field (serde default); treated as no parent, under `default` | agent-resolved | crates/micold-core/src/protocol/messages.rs WorktreeSnapshot; spec.md FR-022, Edge Cases |
| D12 | plan | How many milestones, in what order? | Four: M1 client quick wins (US1, US3, US8, US9), M2 parent link on the wire (Rust), M3 MD3 shell and Settings, M4 sidebar tree, rail, shortcuts; M3/M4 may split a/b at lines named in plan.md if tasks exceed a session | agent-resolved | project preference 3-4 milestones (memory); plan.md Milestones |
| D13 | plan | Wire shape of the parent link | `WorktreeSnapshot.parent_dir` (live parent's dir name) -> `Location.parent_id`; protocol 102->103, MIN_COMPATIBLE stays 97 (JSON control frames, optional field) | agent-resolved | research.md R1; ParentLabel holds a display name, not an id |
| D14 | plan | Icon set for MD3 icon buttons | Add `@expo/vector-icons` 15.1.1 (MIT, latest 2026-12-05); no icon package installed today, Paper shows a placeholder | agent-resolved | research.md R2; Paper MaterialCommunityIcon.tsx |
| D15 | tasks | Plan's M1, M3, M4 exceed one session (31, 50, 23 tasks): split now or keep four? | Split at the plan's own lines into M1a/M1b, M3a/M3b, M4a/M4b: seven PRs. Departs from the 3-4 milestone preference; the constitution's task-size gate is a MUST and plan.md pre-authorised the M3/M4 split. Interim: M3a's navigation icon hides the sidebar, M3b adds the modal drawer below 600 px, M4b the rail. Tasks review 1 F4 (M3a has 27 tasks): kept whole, no further split: the user prefers fewer milestones/PRs, and M3a's two stories share one shell (AppShell's Settings icon opens the page), so a split would add an eighth PR for no new deliverable | agent-resolved | speckit-analyze C1 (HIGH); constitution Task-size gate; plan.md Milestones |
| D16 | tasks | Plan map put FR-032 tooltips partly in M3, but the `shortcut` prop lands in M4b | plan.md FR-032 row moved to M4 (M4b); plan fixed in the tasks commit | agent-resolved | speckit-analyze C7 |
| D18 | milestone | FR-024 "a worktree with changes": the client has no changed-file count per worktree | The Changes icon button shows on every reachable worktree row, as the "Changes" line it replaces did; a count would need a request per worktree or a wire field | agent-resolved | packages/protocol/src/types.ts Location; drift-M4a.md |
| D17 | milestone | FR-030 "from 600 px up": the window or the Changes pane? (Review A M1b r1 F1) | The pane: side by side only when the Changes pane is 600 px or wider (`ChangesView` `width` prop, the pane's estimated width). Beside the 300 px sidebar a 600-947 px window left the diff 16-300 px wide, which FR-030's own goal (a readable diff beside the list) rules out. spec.md FR-030 and US9 scenario 2 now say "when the Changes pane is 600 px or wider" (Review B M1b r2 F1); the user guide says "when the view itself is 600 px or wider" | agent-resolved | Review A M1b r1 F1; Review B M1b r2 F1; apps/client/tests/changes/initialSelection.test.tsx; drift-M1b.md |

| D19 | milestone | M4a open question: a session in a non-default worktree is hidden until its rows are opened | Opening a session opens its worktree and the rows above it once per session opened; a row closed afterwards stays closed. spec.md FR-018 says so | agent-resolved | M4a unit; e2e/sidebar.spec.ts "open by themselves" |
| D20 | milestone | US10 Independent Test and T114 say the Settings tooltip names its shortcut, but data-model *Shortcut* lists no Settings shortcut | No Settings shortcut: inventing one (Ctrl+,) would add an unspecified binding that Safari and Chrome on macOS keep for their own settings. spec.md US10 and T114/T117 now name Go to and the FAB only | agent-resolved | data-model.md *Shortcut*; plan.md FR-032 row |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review | 1 (superseded) | spec.md | ab1cbaca8a27b0e8fc1e198850e769949e180853 | 0f49285b8d811d44da43b9eec37a90618a00ba60:ab1cbaca8a27b0e8fc1e198850e769949e180853 | not run: `claude -p` in this container fails with "Authentication error · Claude Code isn't signed in" |
| Spec review | 1 | design | da68fe5c932a4164ee705f36270cbe38962f3739 | 65f3af4f29c8dbddeac64e8943e61214d41fb6ad:da68fe5c932a4164ee705f36270cbe38962f3739 | CHANGES (2 MAJOR, 3 MINOR); all fixed in 499a2dfddaa583c5ddf9c642f0b703733e3239a4 |
| Spec review | 2 | design | 499a2dfddaa583c5ddf9c642f0b703733e3239a4 | a8a69f63a34eea5df3e64240d8d3aadd1007b5ff:499a2dfddaa583c5ddf9c642f0b703733e3239a4 | CLEAN (2 MINOR: F1 modal-drawer focus order, F2 FAB under the scrim); both applied in the clarify commit (FR-005, FR-038, FR-043, US11 scenario 7) |
| Plan review | 1 | design | d875ab8664aeb5bcb89828e23e24056d52f626b4 | 9bfcaadff1ce110058c3e4347d7c16ab15b48472:ee0207ecd86e41589270e58d500cd6c70c7af7ea | CHANGES (opus; 2 MAJOR, 3 MINOR); all fixed in d875ab8664aeb5bcb89828e23e24056d52f626b4 |
| Plan review | 2 | design | d875ab8664aeb5bcb89828e23e24056d52f626b4 | 46d951cc748355a998509e1599886e544140cb1c:d875ab8664aeb5bcb89828e23e24056d52f626b4 | CLEAN (sonnet, scoped; no findings) |
| Tasks review | 1 | design | 2368d4249d4ff8e2b40b95e7f7457ea1ac2e9fef | 5b6b44beb680772e62b082d6b331bc01bd4cd8e0:647a231cec66ef2cefb09d22c51d300da36b1ac3 | CHANGES (opus; 3 MAJOR, 3 MINOR); F1-F3, F5, F6 fixed in 2368d4249; F4 kept whole, reason in D15 |
| Tasks review | 2 | design | 2368d4249d4ff8e2b40b95e7f7457ea1ac2e9fef | 5b6b44beb680772e62b082d6b331bc01bd4cd8e0:647a231cec66ef2cefb09d22c51d300da36b1ac3 (the diff the reviewer was given) | CLEAN (sonnet, scoped; 1 MINOR: snapshot range recorded here, corrected) |
| Review A M1a (code-review high) | 1 | M1a | 3858b504115120ee3c032543e6c5c88e990bf4c3 | adf809cb09d989744631918f6f73d5ea26b79cdd:6d2b1b9d506b03fb83b5da6a52c8cb7dd99566a9 | CHANGES (opus; 2 MAJOR, 5 MINOR); F1-F5, F7 fixed in 3858b50; F6 comment fixed, behaviour declined (see Declined) |
| Review B M1a (conformance, sonnet) | 1 | M1a | 3858b504115120ee3c032543e6c5c88e990bf4c3 | adf809cb09d989744631918f6f73d5ea26b79cdd:6d2b1b9d506b03fb83b5da6a52c8cb7dd99566a9 | CHANGES (sonnet; 1 MAJOR, 3 MINOR); F1, F2 fixed in drift-M1a.md (3858b50), F4 fixed; F3 needs no fix |
| Review A M1a (code-review high) | 2 | M1a | d0018f0ebae0708218d493aaa5841f192c7eb989 | 9ac1da59c9f45341756ed1689e1801886372fa40:d0018f0ebae0708218d493aaa5841f192c7eb989 | CLEAN (sonnet, scoped; no findings) |
| Review B M1a (conformance, sonnet) | 2 | M1a | d0018f0ebae0708218d493aaa5841f192c7eb989 | 9ac1da59c9f45341756ed1689e1801886372fa40:d0018f0ebae0708218d493aaa5841f192c7eb989 | CLEAN (sonnet, scoped, Verify re-run; 1 MINOR F1 declined, see Declined) |
| Review A M1a (code-review high) | 3 | M1a red-CI fix | c0b20a2fe0f2e761ac33ce9b2cdce388a368e4b6 | 5a5ab7754ee82b40d4a9930fc24bd82e6719616e:c0b20a2fe0f2e761ac33ce9b2cdce388a368e4b6 | CLEAN (sonnet, scoped; no findings) |
| Review A M1b (code-review high) | 1 | M1b | 8ac80d61aff471e27780f0d10a6930c199aadac6 | 5ab27edce000eedf28d7c21bcd6b1066cf63e4f1:4b1a2fc88291e11538d3c92edc5253461ad6f89b | CHANGES (opus; 3 MAJOR, 3 MINOR); F1-F6 all fixed in 9058a542e, e2e checks 8ac80d61a; F1 reads FR-030's 600 px as the pane's width (D17) |
| Review B M1b (conformance, sonnet) | 1 | M1b | 8ac80d61aff471e27780f0d10a6930c199aadac6 | 5ab27edce000eedf28d7c21bcd6b1066cf63e4f1:4b1a2fc88291e11538d3c92edc5253461ad6f89b | CLEAN (sonnet; no BLOCKER or MAJOR; Verify: jest 969, Chromium composer/terminal/changes/pseudo 22 passed) |
| Review A M1b (code-review high) | 2 | M1b fixes | 6f657a59b7d756e422a9e619b41ad0c5940c01c8 | ae7e1a9584e6683dc26499c34ac38d56bb145674:6f657a59b7d756e422a9e619b41ad0c5940c01c8 | CLEAN (sonnet, scoped; no findings) |
| Review B M1b (conformance, sonnet) | 2 | M1b fixes | 6f657a59b7d756e422a9e619b41ad0c5940c01c8 | ae7e1a9584e6683dc26499c34ac38d56bb145674:6f657a59b7d756e422a9e619b41ad0c5940c01c8 | CLEAN (sonnet, scoped; Verify: jest 977, lint 0, typecheck 0, web:export:mock 0, Chromium composer/terminal/changes/pseudo 23 passed; plan-drift no MISSING. 2 MINOR, both fixed, prose only, no new round: F1 spec.md FR-030 and US9 scenario 2 say "Changes pane 600 px or wider" (D17); F2 user guide's pinned-composer condition now names both the 600 px window width and the session pane's 600 px least height (`MIN_SESSION_HEIGHT`), not width alone) |
| Review A M2 (code-review high) | 1 | M2 | 0176f5a8d00ce7f324603d2e4cf07c78e1c655d2 | a82331c27b6c31fed2aa4af6c5562b56e187fb77:79e1a6ade9183713cec3c28834b77cb43384fe8f | CLEAN (opus; 1 MINOR F1 fixed in 0176f5a8d: mockContract test drops the hand-inverted wire round-trip, keeps the three-case asserts; no new round) |
| Review B M2 (conformance, sonnet) | 1 | M2 | 0176f5a8d00ce7f324603d2e4cf07c78e1c655d2 | a82331c27b6c31fed2aa4af6c5562b56e187fb77:79e1a6ade9183713cec3c28834b77cb43384fe8f | CLEAN (sonnet; Verify: targeted tests, api-types --check, protocol jest 209, plan-drift clean, cycle-log C1-C4 red-then-green; quickstart B M2 not runnable here) |
| Review A M3a (code-review high) | 1 | M3a | 389ba53249262a70ad2218d599b20300c514ff49 | 6a8c6a91f86a44e2146b8a701e5f9847172da678:e407ef67739bc199a26852126867551d988500a3 | CHANGES (opus; 1 MAJOR, 2 MINOR); F1 (provider never re-read a returning or failed daemon) fixed test-first in 389ba5324, F2 (narrow Back went home after a wide pick) and F3 (scrolled tone kept on a new view) fixed there too |
| Review B M3a (conformance, sonnet) | 1 | M3a | 389ba53249262a70ad2218d599b20300c514ff49 | 6a8c6a91f86a44e2146b8a701e5f9847172da678:e407ef67739bc199a26852126867551d988500a3 | CLEAN (sonnet; Verify: lint 0, typecheck 0, jest 1063; Chromium topbar, settings, settings-tokens, screenshots, pseudo 33 passed; drift UNPLANNED lines explained in drift-M3a.md); no re-run: no fixes to its own findings |
| Review A M3a (code-review high) | 2 | M3a | b4ced270e4481fae8ca138e5e44794a04e1f7270 | 345ff2f2a75b9461f49b9eb906397c5b473131b0:389ba53249262a70ad2218d599b20300c514ff49 | MINOR-ONLY (sonnet, scoped; F1 browser Back left the pushed flag set: fixed in b4ced270e, effect clears it on the list, e2e added; no new round). Client lint 0, typecheck 0, jest 1065, Chromium settings/topbar/settings-tokens 17 passed |
| Review A M4a (code-review high) | 1 | M4a | 732f7a7a3e4b1f6d5fe1183cd7f4ffe361740557 | 66c73a459a3cdc7419f5e4e7454616ddc2efee28:732f7a7a3e4b1f6d5fe1183cd7f4ffe361740557 | CHANGES (forked code-review skill; 4 important, 4 nit). F1 row buttons still tab stops (tabIndex -1 now; clone Retry/Remove became IconActions), F2 Enter toggled twice on the web (Enter left to the Pressable there), F3 no pointer way to open a row (chevron), F4 daemon/project labels lost status (labels built from status, stale, clone, review), F5 rows re-rendered on every change (Row memoised, `sameRow`, `deps`), F6 open session hid the selected worktree (`currentKey`), F7 collapse under a filter leaked (ignored while filtering): fixed in the M4a fix commit; F8 declined (see Declined) |
| Review A M4a (code-review high) | 2 | M4a fixes | e157d3318099bbaad123b1085ba37cea0383c42d | 23b0fbb9486997aa6bc18b4b31a293468ce30cf5:e157d3318099bbaad123b1085ba37cea0383c42d | CHANGES (forked code-review skill, scoped; 2 important, 5 nit). F1 a chevron click left focus on the chevron (it now focuses its row), F2 project row's Setup kept a stale group in a memoised row (reads the group when pressed), F4 Tab into the tree lands on the open session, F5 `sameRow` compares `parentKey`, F6 "last known" only with a timestamp, F7 unused `project.clone.retry` removed: fixed in the r2 fix commit. F3 (Left under a filter does nothing on a forced-open row) left: see Follow-ups |
| Review A M4a (code-review) | 3 | M4a r2 fixes | 94ddf0f7d | e157d3318:94ddf0f7d | MINOR-ONLY (forked code-review skill, medium, scoped; 3 nits): F1 e2e waits for the row to open before ArrowDown (fixed); F2 Setup item shown when no group (every project row has one; kept); F3 chevron under a filter does nothing (same follow-up as r2 F3) |
| Review A M3b (code-review high) | 1 | M3b | 3e2df01fa7acccc8f0622b206eec9818ee0f8160 | 05b06a3b30df99f18aea07415449f4fc9b5c9ada:3e2df01fa7acccc8f0622b206eec9818ee0f8160 | CHANGES (F1-F8 MAJOR/MINOR, fixed in c6f0b0c2e; cycle-log C5) |
| Review A M3b (code-review high) | 2 | M3b | c6f0b0c2e4e944e4c5e6304d6a96df4fdd607716 | 3e2df01fa7acccc8f0622b206eec9818ee0f8160:c6f0b0c2e4e944e4c5e6304d6a96df4fdd607716 | pending: prompt /tmp/scratch-2174/review-A-M3b-r2.md (sonnet) |
| Review B M3b (conformance, sonnet) | 1 | M3b | 3e2df01fa7acccc8f0622b206eec9818ee0f8160 | 05b06a3b30df99f18aea07415449f4fc9b5c9ada:3e2df01fa7acccc8f0622b206eec9818ee0f8160 | CHANGES (F1-F3 MAJOR, F4 MINOR; red evidence C3/C4, drift rows, slide added in c6f0b0c2e) |
| Review B M3b (conformance, sonnet) | 2 | M3b | c6f0b0c2e4e944e4c5e6304d6a96df4fdd607716 | 3e2df01fa7acccc8f0622b206eec9818ee0f8160:c6f0b0c2e4e944e4c5e6304d6a96df4fdd607716 | pending: prompt /tmp/scratch-2174/review-B-M3b-r2.md (sonnet) |
| Review A M4b | 1 | M4b | b181503d458262bdf5a5682be1dd43f5d3a06678 | 3757cd4f7d7c773e8599a8727616ffc20be43aec:80cdb4d5bf7967836922ea5f925d12f97141fffc | CHANGES (forked code-review skill, high; 1 important, 7 nit). F1 rail New session used a worktree selected in the hidden tree: fixed (ea894a898, e2e drawer.spec "hidden tree", red proved); F2 same session after the Overview not re-revealed: fixed; F3 modified arrows on the resize handle: fixed; F4, F5, F6, F7, F8 declined (see Declined) |
| Review A M4b | 2 | M4b | b181503d458262bdf5a5682be1dd43f5d3a06678 | f3f94730a7827fd92fc8f908f7abcd97284af883:ae5f6c58e2db252d84044e1642f96243fe3e5397 | CHANGES (forked code-review, medium, scoped; 1 important, 3 nit). F1 r1's unmount cleanup cleared a phone's modal-drawer pick: moved to the home screen on collapse (b3504187d); F3 comment fixed; F4 e2e finds the row by name; F2 (`nativeEvent.key` fallback) declined: react-native-web passes `key` at the top level, e2e keyboard resize green |
| Review A M4b | 3 | M4b | b181503d458262bdf5a5682be1dd43f5d3a06678 | 414ff0587d954c5a01bd06619eb4be06dd1d05d0:b3504187df8836a4f330313e2ad0791b11711298 | MINOR-ONLY (forked code-review, medium, scoped). F1 "important": a selection kept when the window narrows below 600 px; the same on origin/main (no cleanup there), so not a defect of this diff, yet fixed (b181503d4, e2e drawer.spec "narrows"); F2-F4 nits fixed (comment, effect block body, e2e asserts the row is selected). Round limit reached; no further round |
| Review B M4b (conformance, sonnet) | 1 | M4b | 0e604b6df | 4e241b222:0e604b6df | MINOR-ONLY (F1 T109 RTL e2e not possible on react-native-web, drift-M4b.md; F2 no e2e for Alt+N with no daemon online, nor `?`/Alt+N typed into the terminal; F3 Firefox/WebKit left to CI; F4 nit Go to tooltip). Left as follow-ups |

## Declined review findings

- Review A M4b r1 F4 [nit] (Alt+N on Dvorak matches the physical N): declined, FR-033 and the clarification require `code === "KeyN"`. F5 [nit] (pane width estimate lags during a drag): kept, it reflows on release. F6 [nit] (shortcut in tooltips on native): the guard broke the native-rendered components jest project and the client ships to the web only; reverted (ae5f6c58e). F7 [nit] (sheet lists shortcuts with no handler on Settings): declined, SC-010 asks for 100% of shortcuts. F8 [nit] (`clamp` beside `clampWidth`): kept, the handle is generic over its bounds.

- Review A M1a r1 F6 [MINOR] (dialogStack: `defaultPrevented` can never be true in the window capture listener, so inner widgets cannot take Escape first): comment corrected (3858b50); behaviour kept. The capture phase is required because react-native-web's TextInput stops Escape from bubbling (research R4), and no M1a widget inside a dialog needs Escape for itself. The check still covers another capture listener on `window` that ran first.
- Review B M1a r1 F3 [MINOR] (latency.test.tsx rewritten): the reviewer asked for no fix; the change narrows the query to the tree's rows only, reason in drift-M1a.md.
- Review B M1a r2 F1 [MINOR] (`attentionSessions` in attention.ts has no production caller now that AttentionList reads `triage().needsYou`; only tests use it): kept. Deleting it and repointing two tests is a code change after both round-2 CLEAN verdicts, which would void them for a MINOR; it is a one-line filter over `needsYou` and harmless. Listed under *Follow-ups not done*.

- Review A M4a r1 F8 [nit] (`buildTree` duplicates `sidebarTree`'s grouping): kept both. `sidebarTree` feeds the Overview's triage, the Setup dialog's project group and the old row model; folding it into `buildTree` reshapes those callers for no behaviour change, outside M4a's tasks. Both are memoised per snapshot.

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- M4b Review B MINOR: T109's RTL e2e is not possible (react-native-web pins isRTL false); rail/breadcrumb/FAB mirroring untested. No e2e for Alt+N with no daemon online, or for `?`/Alt+N typed into the xterm terminal.

- M4b unit (review A r2): below 600 px a worktree picked in the modal drawer is lost when the drawer closes (its history entry pops and the router remounts the home screen), so the floating FAB opens on the open session's worktree; pre-existing on origin/main, not fixed here.
- M4b unit: no RTL e2e for the drawer, rail and resize handle (react-native-web pins `I18nManager.isRTL` to false and no RTL locale exists; jest covers the mirrored keys). M4a's review B MINORs on the pseudo-locale tree and the sticky header are folded into M4b; the Settings route drawer is still not (drift-M4b.md). M4a's Review B conformance re-dispatch not run (left noted). Drawer and shortcuts e2e ran in Chromium only locally.

- M4a unit (red CI): real-stack e2e failed because sessions in non-default worktrees are collapsed by default (by design, `defaultExpanded`); stack.spec/terminal.spec now reveal the row via the sidebar filter. Product question left open: should the open session's worktree auto-expand? Not in spec. Review B MINORs not done: pseudo-locale assertion over sidebar-tree incl. filtered state (e2e/pseudo.spec.ts) and a check that filter/FAB/Add project stay visible while the tree scrolls.
- M4a unit: local checks at the PR head: client jest 1122, lint 0, typecheck 0, Chromium mock e2e 112 passed before the r2 fixes and sidebar/dialogs/projects/smoke after; Firefox/WebKit left to CI. No Rust changed since 40c0eec1c and `scripts/gate.sh` stops at `cargo nextest` here, so it was not run: CI runs the full gate.
- M4a unit: under a filter, Left on a forced-open row does nothing (opening and closing wait for the filter to clear); WAI-ARIA would move to the parent. Review A r2 F3, nit.
- M4a unit: Review B (conformance) not run: this unit had no subagent tool (no `Agent`), and review A ran through the forked `code-review` skill. The orchestrator should dispatch review B on the PR's head.
- M4a unit: the Settings route still has no drawer (M3b follow-up), not folded: it needs the filter state and the home screen's navigation lifted out of `index.tsx`. Fits M4b.

- M3b unit (r1 fixes): client jest 1101, lint 0, typecheck 0, Chromium mock phone+md3 25 passed. No Rust changed since the M3b gate run (fmt/clippy green; env-only red `a_signed_commit_succeeds_with_the_delivered_key`), so `scripts/gate.sh` not re-run.

- M3b unit: `scripts/gate.sh` (nextest shimmed to `cargo test`) at 3e2df01f: fmt and clippy green; one env-only failure, `micold-daemon session_extras::tests::a_signed_commit_succeeds_with_the_delivered_key` (no ssh-keygen signing here), GATE_EXIT=101, `scripts/tests/*.test.sh` not run. No Rust changed. Client jest 1097, lint 0, typecheck 0, Chromium mock e2e 105 passed; Firefox/WebKit left to CI.
- M3b unit: the Settings route still has no drawer (its navigation icon writes `drawerCollapsed` only); the drawer's tree needs the home screen's navigation. Fits M4a/M4b (drift-M3b.md).
- M3b unit (r1 fixes): `e2e/md3.spec.ts`'s filled/text-button counts are heuristics over computed styles (Paper exposes no button mode in the DOM); the filled count now matches a labelled button on an opaque saturated fill. Review A r1 F2 (Tab trap under a dialog), F3 (narrow comment open), F8 and the drawer slide have no automated test (cycle-log C5).
- M3b unit: an unused catalog pair remains (`changes.close`, `changes.refresh` now only the labels are shown); the catalog tests did not object.

- M3a unit (round-2 MINOR F1): the new e2e `after the browser's Back to the list, a wide pick then the narrow Back stays in Settings` passed in Chromium (mock build) with the fix stashed too, so it guards the behaviour but did not reproduce the stale flag; the fix (an effect clearing `pushed` on the list) is defensive.
- M3a unit: the Settings route has the top app bar, but its navigation icon only writes `drawerCollapsed` (no sidebar on that page) until M3b makes the drawer app-wide (drift-M3a.md). IconAction has no `shortcut` prop until M4b's registry. A disabled IconAction's reason shows on hover and long press, not keyboard focus (it leaves the tab order).
- M3a unit: `scripts/gate.sh` stopped at `cargo nextest` (GATE_EXIT=101); `scripts/tests/*.test.sh` not run here; Firefox and WebKit e2e left to CI.
- M2 orchestrator: `mutants on the diff` failed on #2183 (advisory, not inspected); `tests/sidebar/latency.test.tsx` 100 ms bound flaked once in CI (119 ms).
- M2 unit: `scripts/gate.sh` fmt and both clippy passes green at 79e1a6ade, stopped at `cargo nextest` (not installed), so the full Rust suite and `scripts/tests/*.test.sh` are left to CI; targeted M2 tests green (core lib 2443, core protocol/schema tests 86, daemon M2 lib 2, `--test mcp worktree_parent` 41, `--test orchestrator ws_projects` 7, api-types --check, protocol jest 209, client jest 982). Quickstart §B M2 (live daemon) not run in the cloud container.
- M1a unit: delete `attentionSessions` (apps/client/src/features/attention/attention.ts) and point tests/attention/needsYou.test.ts and tests/attention/attention.test.tsx at `needsYou` (Review B r2 F1). Not folded into M1b: no M1b task touches attention.ts or its tests (M1b is composer, terminal, Changes); fits M4a (sidebar tree) or a chore.
- M1a unit: the full `mise run gate` could not run in the cloud container (no mise; `cargo nextest` not installed, GATE_EXIT=101 at the test step). The diff is client-only (TypeScript, docs, specs); client lint, typecheck, jest (942) and the Chromium e2e suite (55) passed. Tree recorded in autopilot-gate-ok; CI runs the full gate.
- M1b unit: `scripts/gate.sh` at 4b1a2fc88: fmt, clippy (core, workspace) and doctests passed; GATE_EXIT=101 at `cargo nextest` (not installed), as in M1a, so `scripts/tests/*.test.sh` did not run. The diff is client-only: client lint, typecheck, jest (969) and the Chromium e2e suite (60, incl. composer, terminal, changes, pseudo) passed. Firefox/WebKit left to CI.
- M1b unit (review fixes): the round-1 fix tests were written with their fixes, not run red first (drift-M1b.md); F4 (ChoiceChip focus back after a pick) has no automated test.
- M1b unit (review fixes): client lint, typecheck, jest (977) and a fresh `web:export:mock` + Chromium e2e (60; composer.spec 3 incl. two new checks) passed at 8ac80d61a. `scripts/gate.sh` not re-run: no Rust changed since its fmt/clippy pass at 4b1a2fc88, and it stops at `cargo nextest` here.
- M1b unit: below 600 px the composer is not pinned (the home route is one scrolling page until M3b's phone levels); recorded in drift-M1b.md and the user guide.
- M1a unit (2026-12-05): `Choice` (radio/checkbox) renders no `aria-checked` on the web (react-native-web ignores `accessibilityState.checked`), so screen readers and Playwright cannot read a kind or location pick. Pre-existing; not in M1a's tasks.
- M1a unit: the e2e specs ran in Chromium only (Chrome for Testing 158 via `PW_CHROMIUM_CHANNEL=chrome`); Firefox and WebKit could not be downloaded in the cloud container (cdn.playwright.dev blocked). CI runs all three.
- Plan unit (2026-12-05): `branch-start.sh` rebased the branch onto origin/main; undone (`reset --hard 705173bf7`) and `git merge origin/main` instead, since cloud refuses force-push. Later units in cloud: skip `branch-start.sh`, merge main in.



M3b merged as PR #2188 (squash 40c0eec1c). Reviews: A r1 CHANGES (8 MAJOR fixed), r2 CLEAN (2 of 3 MINOR fixed); B r1 CHANGES, r2 drift rows added. CI fixes: phone scroll-restore e2e tapped an off-screen row and raced WebKit smooth scroll; real-stack e2e used End session/Rename now in session-menu and role names duplicated by FAB/Overview (now testIDs); US3-3 counts session-attention. Flakes re-run: daemon ws_terminal::an_evicted_position_starts_with_a_gap, client tests/sidebar/latency.test.tsx (102 ms vs 100). Next: M4a; merge this branch's ledger in. Same cloud orchestration as the M3a note.

## Close-out (2026-12-06)

Checks: `speckit-tdd-verify` FAIL (tdd/verification.md; HIGH F1-F3 cleared in the close PR: T122-T124; T125-T129 left, reasons in tasks.md). `speckit-converge` not run: no unbuilt behaviour found; every task T001-T124 ticked; plan-drift.sh is blind to `.ts`/`.tsx` (its extension list lacks them), so TypeScript drift rests on the per-milestone drift-M*.md and Review B (M1a, M1b, M2, M3a, M3b, M4b CLEAN or MINOR-ONLY; M4a's Review B never ran, its tasks and files checked by hand in the close unit: every named file exists). This unit had no subagent tool: the diff was reviewed through the forked `code-review` skill (low): no findings. One real defect found by a new e2e and fixed: `ChoiceChip` did not return focus to the chip on the web (the ref was the wrapper).

Local checks at close: client lint 0, typecheck 0, jest 1169, Chromium mock e2e 138 (full suite plus the three new cases); Firefox/WebKit left to CI.

### E2E coverage (project rule: every behaviour covered by e2e)

| Story / FRs | e2e spec files | Status |
|---|---|---|
| US1 Overview triage (FR-001-004, SC-001, SC-006) | overview.spec, smoke.spec | covered |
| US2 phone levels, header, back (FR-005, FR-006, SC-002) | phone.spec, screenshots.spec, navigation.spec | covered; gap: a worktree picked in the modal drawer is lost when it closes (known bug, no test) |
| US3 dialogs (FR-009-012, SC-004, SC-005) | dialogs.spec (Escape on 7 dialogs and the switcher, Start alone, location search added in close) | covered |
| US4 Settings (FR-013-017, SC-008, SC-009) | settings.spec, settings-tokens.spec, settings-allowlist.spec, daemons.spec, pseudo.spec | covered |
| US5 top bar, sign-in (FR-007, FR-008, SC-007) | topbar.spec, screenshots.spec | covered |
| US6 tree (FR-018-020, FR-023, FR-024, SC-003) | sidebar.spec, projects.spec, stack/*.spec | covered on the mock; FR-022's `parent_id` on the real wire is covered by Rust and protocol tests only (no stack e2e); FR-024 shows the Changes icon on every row (D18) |
| US7 resize, rail (FR-025, FR-026) | drawer.spec, topbar.spec, screenshots.spec | covered; RTL mirroring not possible on react-native-web (jest only) |
| US8 composer, terminal (FR-027-029) | composer.spec (focus return added in close), terminal.spec | covered |
| US9 Changes opens on a file (FR-030) | changes.spec | covered; narrow Changes comment open not covered (no mock comment) |
| US10 shortcuts (FR-031-033, SC-010) | shortcuts.spec | covered; not covered: Alt+N with no daemon online, `?` and Alt+N typed into the terminal |
| US11 MD3 layout (FR-038-043, SC-011-014) | md3.spec, screenshots.spec, drawer.spec, phone.spec | covered; SC-014 is a lint rule (jest tests/lint) not e2e |
| FR-034 i18n, FR-035 a11y | pseudo.spec, md3.spec, sidebar.spec, drawer.spec, shortcuts.spec (axe) | covered |
| FR-036 tooltips, focus, touch targets | shortcuts.spec, md3.spec, drawer.spec | covered |
| FR-037 user guide | none | docs; no e2e by nature |

Not e2e at all: the Settings page has no drawer (known gap, not built); M4a Review B never ran (checked by hand).
