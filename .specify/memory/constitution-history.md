# Constitution amendment history

Sync Impact Reports moved out of `constitution.md`, so the skills that load the constitution on
every run read only the principles. Newest report first; prepend the next one here.

```text
SYNC IMPACT REPORT
==================
Version change: 4.4.0 -> 4.5.0
Bump rationale: MINOR -- Principle IX's list of the top level gains the flow framework in `flow/` (#3060).
  It materially expands what the principle permits there, a narrow and named expansion like those of
  1.5.0, 1.7.0 and 4.3.0, and is no wording change. The framework serves projects that never use
  Micold and has its own language and layout: `packaging/` holds build files of images, `packages/`
  is the pnpm workspace, `scripts/` holds this repository's own tools. No principle is removed or
  redefined. Approved by the owner, 2026-12-27.
Templates requiring updates: none.
```

```text
SYNC IMPACT REPORT
==================
Version change: 4.3.0 -> 4.4.0
Bump rationale: MINOR -- Principle IX gains five design rules for operations (#3000, the pilot of
  the architecture review): entry points only translate, a use case names only the interfaces it
  uses, work over time is a step function in micold-core, platform imports no domain, no interface
  for one caller and one implementation unless a test needs it. No principle is removed or
  redefined; existing code moves one operation at a time.
Templates requiring updates: none.
Follow-up: whether to move further operations is the owner's decision after the pilot.
```

```text
SYNC IMPACT REPORT
==================
Version change: 1.8.0 → 2.0.0
Bump rationale: MAJOR — Principle V is replaced (Rust + iced → TypeScript + React Native
  client over a Rust core) and Principle VI is redefined (three-platform parity → Linux
  daemons, three-browser client); both are backward-incompatible governance changes. Approved
  by jaro, 2026-11-14 (issue #1949, part of #1722).

  The web client replaces iced. IV is amended: local mode works offline on one machine with no
  external service; an opt-in network deployment uses PostgreSQL and GitHub/Google sign-in.
  VI is rewritten after macOS and Windows were dropped (#1897, PR #1904). VIII's builder-API
  clause becomes "typed props, React idiom". Technology constraints (Client, Persistence,
  Distribution) and the Cross-platform gate (now Platform gate) follow.

Modified in 2.0.0:
constitution.md (Principles IV, V, VI, VIII; Technology constraints; TDD and Platform gates;
  Component-reuse gate)
.specify/templates/tasks-template.md (Principle VI references)
.specify/templates/plan-template.md (Constitution Check: IV, V, VI, VIII)
.claude/skills/speckit-autopilot/rubrics/spec.md (Principle VI reference)
CLAUDE.md (stale `mise run app` macOS-bundle bullet removed)
```

```text
SYNC IMPACT REPORT
==================
Version change: 1.7.0 → 1.8.0
Bump rationale: MINOR — a new quality gate (Task-size gate) is added to Development Workflow
  & Quality Gates; no principle is removed or redefined.

  Every task MUST be small enough to implement in one working day. Measured agent usage
  showed that the longest autopilot sessions (500–650 calls over 4–13 days) grew their
  context from about 45k to 200–360k tokens, so each late call cost several times an early
  one; the same work split into day-sized tasks, each in a fresh session, costs far less and
  is easier to review.

Modified in 1.8.0:
constitution.md (Development Workflow & Quality Gates: Task-size gate)
```

```text
SYNC IMPACT REPORT
==================
Version change: 1.6.1 → 1.7.0
Bump rationale: MINOR — Principle III's prohibition on a Default session touching worktrees
  gains one narrowly-scoped, explicitly-named exception: a Default session MAY create a
  worktree by calling the application's agent tool server (the MCP `create_worktree` tool).
  Consistent with 1.3.0, 1.5.0 and 1.6.0, which each treated a narrow, named expansion of
  what is permitted as MINOR rather than PATCH.

  The amendment exists because the prohibition, as written, stopped a session in the project
  root from doing the one thing the principle wants done through the application: handing
  work to an isolated worktree. A user asking a Default session to "create a worktree and a
  session for this issue" got `refused_by_policy`, and the remaining routes were to do the
  work in the shared checkout or to run `git worktree add` by hand — the two outcomes
  Principle III exists to prevent. The tool server's `create_worktree` is the create-worktree
  dialog's own operation, so permitting it keeps the lifecycle inside the application.

  The exception is deliberately one verb wide and one route wide. Rename and delete stay
  forbidden for a Default session, through the tool server as much as through git, because
  they change or destroy a location other sessions run in. Creating by any other means than
  the tool server stays forbidden, because only that route records the worktree as created by
  the application.

Modified in 1.7.0:
  - Principle III — gains the "Exception — creating a worktree through the application's tool
    server" bullet; the Rationale gains the reason the exception is create-only.
  - Templates: ✅ no template restates the Default-session prohibition, so none required a
    matching edit.

Follow-up the amendment does not perform (all four landed with feature 034 milestone M6, in the
same pull request as the amendment):
  - ✅ `specs/034-daemon-mcp-server/spec.md` FR-015a and its `contracts/mcp-tools.md` — stated that a Default
    caller was refused all three worktree mutations.
  - ✅ `crates/micold-core/src/mcp/policy.rs` — `decide` refused `Operation::CreateWorktree`
    for a Default caller, and `PRINCIPLE_III`'s message named "create".
  - ✅ `crates/micold-core/src/mcp/tools.rs` — the `create_worktree` description ended "A
    session running in the project root (Default) is refused."
  - ✅ `docs/user-guide/agent-tools.md` — said a `default` session could not create or rename
    worktrees.

Prior report (1.6.0 → 1.6.1):
Version change: 1.6.0 → 1.6.1
Bump rationale: PATCH — the Documentation gate obliges exactly what it obliged before. What
  changes is that the gate now names the check that enforces it, the declaration that check
  reads, and the label that waives it. Nothing is newly required and nothing newly permitted,
  so this is a clarification rather than a material expansion.

  The amendment exists because the Documentation gate was the only one of its three siblings
  left standing on its wording alone. The TDD gate names `.gitattributes`/`micold-docs` and
  `crates/micold-core/tests/documentation_is_not_read.rs`; the Cross-platform gate defers to
  it by reference; the Documentation gate named nothing, so "user-facing changes MUST update
  the user guide" was a rule a reviewer had to remember. Feature 028 built the missing
  enforcer (`scripts/check-user-guide-updated.sh`, two steps in `ci.yml`'s `docs` job and 38
  cases of its own), and 1.6.0's own report closed by asking for exactly this: "Any future
  widening of the declaration SHOULD arrive with the same kind of check." The declaration was
  widened — `.gitattributes` gained `micold-user-facing` and `micold-user-guide` — and the
  check arrived with it. Recording it here is what keeps the gate's authority and the
  pipeline's behaviour the same document.

Modified in 1.6.1:
  - Development Workflow & Quality Gates, Documentation gate — gains an "enforcer" sub-bullet
    naming `scripts/check-user-guide-updated.sh`, the two `.gitattributes` attributes it reads,
    its fail-closed behaviour, and the `docs-not-needed` label.
  - Templates: ✅ no template carries the Documentation gate's mechanism, so none required a
    matching edit.

  Principle VII is deliberately untouched. It states the obligation; the gate states how the
  obligation is checked — the same division 1.6.0 drew between Principle VI and the TDD gate.

Prior report (1.5.0 → 1.6.0):
Version change: 1.5.0 → 1.6.0
Bump rationale: MINOR — the all-three-platform CI mandate gains one narrowly-scoped,
  explicitly-named exemption: a change whose every touched path is declared documentation MAY skip
  the suite. Consistent with 1.3.0 (Principle III's Default-session exception) and 1.5.0
  (Principle I's showcase-glue path), both of which treated a narrow, explicitly-named expansion of
  what is permitted as MINOR rather than PATCH.

  This amendment deliberately edits **three** statements, not one. The mandate appears in
  Principle VI's CI bullet, in the TDD gate, and in the Cross-platform gate; amending only the gate
  that prompted the work would have left the principle itself forbidding what the pipeline does. A
  gate narrowed in one place and left standing in two is not narrowed, it is contradicted — the
  same erosion 1.5.0's report objected to, approached from the other direction. Found by feature
  023's /speckit-analyze pass (finding D1): the plan originally named only the TDD gate.

Modified in 1.6.0:
  - Principle VI — the CI bullet is scoped to changes able to affect what is built or tested, and
    points at the Cross-platform gate for the exemption's definition.
  - Development Workflow & Quality Gates, TDD gate — scoped to changes able to affect what is
    built, linted, packaged, or tested, and carries the documentation-only exemption in full,
    including the declaration's location and the check that enforces its precondition.
  - Development Workflow & Quality Gates, Cross-platform gate — scoped by reference to the TDD
    gate's exemption.
  - Templates: ✅ `.specify/templates/plan-template.md` — the Principle VI Constitution-Check line
    ("CI covers all three") was left imprecise by this amendment and is updated in the same change
    to "CI covers all three for any change able to affect the build".

  Following 1.5.0's precedent, the exemption does not stand on its own wording:
  `crates/micold-core/tests/documentation_is_not_read.rs` asserts on every build that nothing under
  test reads a declared documentation path, so the precondition is checked rather than reviewed. It
  earned its place before it was written — the changelog is `include_str!`'d into the binary, so
  `CHANGELOG.md` is a build input and is explicitly carved out of the declaration. Any future
  widening of the declaration SHOULD arrive with the same kind of check.

Prior report (1.4.1 → 1.5.0):
Version change: 1.4.1 → 1.5.0
Bump rationale: MINOR — Principle I's GUI/process-spawn exception gains one further covered
  location: a development-only binary's own render glue (`src/showcase/`), introduced by feature
  020's component showcase. Its glue (`src/showcase/main.rs`, `src/showcase/gallery.rs`) is
  structurally unreachable from `tests/` for exactly the reason the exception already names, and
  its decision logic lives in a render-free reducer (`src/showcase/state.rs`) exactly as `app.rs`
  does. The rule the exception states is unchanged — thin glue with no decision logic, branching,
  or business rule of its own MAY be validated by a recorded `quickstart.md` procedure; anything
  with decision logic MUST still land in tested render-free logic first and MUST still follow
  Red-Green-Refactor there. Treated as MINOR by the same reasoning as 1.3.0 (Principle III's
  Default-session exception: one further sanctioned location, explicitly a material expansion) and
  1.2.0 (Principle VIII's builder-API sub-rule).

  Deliberately NOT a PATCH, though it was first drafted as one on the analogy of 1.4.1. That
  amendment corrected the exception's *description* of why `src/main.rs` and `src/ui/` are
  unreachable from `tests/`, and changed the set of exempt code not at all. This one adds a path:
  before it, code in `src/showcase/gallery.rs` was ordinary production code requiring a covering
  test; after it, that code may be validated by a manual procedure instead. The path list is
  constitutive rather than illustrative — it is what a reviewer checks a diff against — so
  extending it is an expansion, and a NON-NEGOTIABLE principle whose coverage can be widened by an
  edit filed as "wording" is a principle that erodes quietly.

Modified in 1.5.0:
  - Principle I — the GUI/process-spawn exception's covered locations now include a
    development-only binary's own render glue (`src/showcase/`) alongside `src/main.rs` and
    `src/ui/`, and the exception names `showcase/state.rs` beside `app.rs` as a render-free reducer
    it does NOT cover.
  - Templates: no edit required — `.specify/templates/plan-template.md`'s Principle I line asks
    for a TDD confirmation and names no paths, so it neither widens nor conflicts with this
    amendment.
  Follow-up (non-artifact): feature 020's `/speckit-analyze` pass raised this (finding C1). The
    plan's substantive claim was already sound — every state transition lives in the tested
    reducer — but the principle's text did not cover the paths it relied on. Because this widens a
    NON-NEGOTIABLE principle's exemption, it does not stand on the amendment alone:
    `crates/micold-client/tests/showcase_glue.rs` asserts that the two glue files hold no branch on
    showcase state, so the exception's precondition ("no decision logic of its own") is checked on
    every build rather than left to review. Any future extension of this path list SHOULD arrive
    with the same kind of check.

Prior report (1.4.0 → 1.4.1):
Version change: 1.4.0 → 1.4.1
Bump rationale: PATCH — a retrofit/convergence sweep (found via /speckit-converge on feature
  004-material-icons) confirmed Principle I's GUI/process-spawn wiring exception still described
  the codebase's *original* architecture (a single crate with a `gui` Cargo feature gating a
  render-free `lib` core vs. a `gui`-only binary). The workspace has since split into three crates
  (`micold-core`, `micold-client`, `micold-daemon`, introduced by feature 010-daemon-session-
  persistence); `micold-client` has no `gui` feature and unconditionally depends on `iced`, and it
  is where the render-free reducer (`app.rs`) and other pure modules now live alongside the actual
  rendering code. Tests still run headlessly without a display in practice — the exception's
  underlying rule (thin glue with no decision logic of its own MAY use quickstart.md validation)
  is unchanged — only the description of which crates/features provide the boundary was stale.
  Wording-only clarification, no principle added, removed, or materially expanded: PATCH.

Modified in 1.4.1:
  - Principle I — corrected the GUI/process-spawn wiring exception's description of the
    codebase's crate/feature split to match the current core/client/daemon workspace, replacing
    the stale single-crate "`gui`-feature binary" / "render-free `lib` core vs. `gui`-only binary"
    framing. The exception's actual rule is unchanged.
  - Templates: no edit required — none of the templates name the `gui` feature or crate layout
    directly.
  Follow-up (non-artifact): the same stale "`gui` feature" / "cargo test --no-default-features"
    language recurs across several early features' plan.md/tasks.md/CLAUDE.md (e.g. feature 004's
    FR-008, CLAUDE.md's description of `mise run test`). Not corrected here — out of scope for a
    single constitution patch; left for those artifacts' own convergence passes or a dedicated
    documentation sweep, per user decision during this retrofit session (not per-feature
    duplication).

Prior report (1.3.0 → 1.4.0):
Version change: 1.3.0 → 1.4.0
Bump rationale: MINOR bump — Principle I (Test-First Development) gains one narrowly-scoped,
  explicitly-named exception: thin GUI/process-spawn wiring in the `gui`-feature binary
  (`src/main.rs`, `src/ui/`) that only invokes already-unit-tested pure/core logic, with no
  decision logic or branching of its own, MAY be validated by a recorded `quickstart.md` manual
  procedure instead of an automated test — because this codebase's binary/library split (the
  render-free `lib` core vs. the `gui`-only binary) makes such glue structurally unreachable from
  `tests/`. This formalizes a practice already used (and already merged) in features 006 and 010,
  rather than introducing a new allowance. Treated as MINOR, consistent with how Principle III's
  1.3.0 Default-session exception and Principle VIII's 1.2.0 builder-API sub-rule were both
  treated as MINOR narrow expansions rather than MAJOR redefinitions.

Modified in 1.4.0:
  - Principle I — added the GUI/process-spawn wiring exception: this specific, narrow category of
    code MAY rely on `quickstart.md` validation instead of an automated test; all other production
    code is unaffected — the NON-NEGOTIABLE Red-Green-Refactor requirement is untouched for
    anything with decision logic, branching, or business rules of its own.
  - Templates: no edit required — `.specify/templates/plan-template.md`'s Constitution Check
    Principle I line already asks for the same TDD confirmation this exception narrows, not
    broadens.
  Follow-up (non-artifact): tracked by feature `specs/011-env-include-script/` — its
    `/speckit-analyze` pass surfaced that several of its tasks rely on this exact undocumented
    practice (mirroring features 006/010's own precedent), which prompted this amendment rather
    than leaving the tension unresolved.

Prior report (1.2.0 → 1.3.0):
Version change: 1.2.0 → 1.3.0
Bump rationale: MINOR bump — Principle III (Native Worktree Integration) gains one
  narrowly-scoped, explicitly-named exception: a session MAY now map to the project's
  own root directory (presented to users as "Default") instead of a git worktree. This
  is a material expansion of the principle's allowed session locations, not a removal
  or redefinition of its core commitment — worktree-bound sessions are entirely
  unaffected, the app still owns worktree lifecycle natively, and no other non-worktree
  location is sanctioned. Treated as MINOR, consistent with how Principle VIII's 1.2.0
  builder-API sub-rule (a comparable in-scope tightening/expansion) was treated as MINOR
  rather than MAJOR.

Modified in 1.3.0:
  - Principle III — added the "Default" project-root session exception: every session
    MUST map to either a git worktree or the project's root directory (the sanctioned
    "Default" location); no other non-worktree location is permitted. A Default session
    MUST NOT create/modify/remove a worktree and MUST NOT be presented as one.
  - Development Workflow & Quality Gates — Isolation & lifecycle gate now also requires
    integration-test coverage of the Default-session exception, not just worktree
    lifecycle.
  - Templates: ✅ .specify/templates/plan-template.md — Principle III Constitution-Check
    line updated to name the Default exception.
  - Templates: ✅ .specify/templates/spec-template.md — technology-agnostic; no principle
    conflict, no edit required.
  - Templates: ✅ .specify/templates/tasks-template.md — no task-category change required;
    the Default exception is covered by the existing Isolation & lifecycle gate's
    integration-test requirement.
  - Templates: ✅ .specify/templates/checklist-template.md — generic sample items; no
    principle references to reconcile, no edit required.
  Follow-up (non-artifact): tracked by feature `specs/010-root-dir-session/` (start a
    session in the project root without a worktree). This amendment was made to unblock
    that feature's `/speckit-plan` Constitution Check gate. User-guide docs
    (`docs/user-guide/worktrees-and-sessions.md`, `README.md`) still describe only
    worktree-bound sessions — intentionally left as-is here, since the Default-session
    behavior does not exist yet; updating them is that feature's own Documentation gate
    (Principle VII) deliverable, not part of this constitution amendment.

Prior report (1.1.0 → 1.2.0):
Version change: 1.1.0 → 1.2.0
Bump rationale: MINOR bump — Principle VIII (Reusable UI Component Foundation) was
  materially expanded with a builder-style component-API convention, and the
  Component-reuse review gate was tightened to enforce it. Additive expansion of an
  existing principle and its gate; no principle removed or redefined (MINOR, not MAJOR).

Modified in 1.2.0:
  - Principle VIII — added the builder-API rule: shared components expose a chainable
    builder terminating in `.into()` (iced widget idiom), not free/procedural functions
    with many positional parameters.
  - Development Workflow & Quality Gates — Component-reuse gate now rejects shared
    components added/edited as free-function/many-parameter signatures instead of the
    chainable builder-into-Element form (unless justified and recorded).
  - Templates: ✅ .specify/templates/plan-template.md — Principle VIII Constitution-Check
    line updated to name the builder-API convention.
  Follow-up (non-artifact): existing shared components in `src/ui/material/`
  (`icon_button`, `tree_view`, `toolbar`, `menu_trigger`, `menu_overlay`, `with_tooltip`,
  and feature 006's `terminal_pane`) SHOULD be migrated to the builder form; new
  components MUST follow it. Tracked as implementation tasks, not a deferred placeholder.

Prior report (1.0.0 → 1.1.0):
Version change: 1.0.0 → 1.1.0
Bump rationale: MINOR bump — a new core principle (VIII. Reusable UI Component
  Foundation) was added along with a matching Component-reuse review gate under
  Development Workflow & Quality Gates. No existing principle was removed or
  redefined, so this is additive (MINOR), not MAJOR.

Principles (final set — 8):
  - I.    Test-First Development (NON-NEGOTIABLE)
  - II.   Native Multi-Session Support
  - III.  Native Worktree Integration
  - IV.   Local-First Storage (NON-NEGOTIABLE)
  - V.    Rust + iced Stack
  - VI.   Cross-Platform Parity
  - VII.  Documentation as a First-Class Citizen
  - VIII. Reusable UI Component Foundation           (added in 1.1.0)

Added sections / expansions:
  - Core Principles — added Principle VIII (Reusable UI Component Foundation):
    UI built from a shared, reusable component library; features MUST reuse or
    extend shared primitives rather than fork bespoke one-off widgets. Kept at
    principle altitude — no specific component inventory hardcoded.
  - Development Workflow & Quality Gates — added Component-reuse gate: a change
    that introduces a duplicate/one-off widget instead of reusing or extending a
    shared primitive MUST be rejected in review unless explicitly justified and
    recorded.
  - (1.0.0) Technology, Storage & Licensing Constraints — Distribution clause
    (open source under an OSI-approved license; releases MUST ship Linux, macOS,
    and Windows builds).
  - (1.0.0) Governance — open-source contribution clause.

Removed sections: none

Templates requiring updates:
  - ✅ .specify/templates/plan-template.md — Constitution Check gets a new
       Principle VIII checkbox (component reuse).
  - ✅ .specify/templates/tasks-template.md — Test-First language already
       reconciled (tests MANDATORY); documentation surfaced as a mandatory
       per-story deliverable (Principle VII); no change required for VIII.
  - ✅ .specify/templates/spec-template.md — technology-agnostic; no principle
       conflict, no edit required.
  - ✅ .specify/templates/checklist-template.md — generic sample items; no
       principle references to reconcile, no edit required.

Follow-up TODOs:
  - Non-artifact: mise.toml declares `uv` only; add the Rust stable toolchain to
     satisfy Principle V + Technology Constraints. Tracked as an implementation
     task, not a deferred constitution placeholder.
  - Non-artifact: choose and add the OSI-approved LICENSE file required by the
     Distribution constraint and Governance section.
```

## 3.0.0 (2026-12-09)

Version change: 2.0.0 -> 3.0.0 (MAJOR: Principle I exception removed).

- Removed: Principle I "GUI/process-spawn wiring" exception. It named the iced
  `micold-client` (`src/main.rs`, `src/ui/`, `src/showcase/`), deleted in PR #2048;
  the React Native client is testable with jest and Playwright, so no exception is needed.
- Added: Principle I e2e requirement for every fix and milestone (owner, 2026-12-06).
- Changed: Principle II restart persistence now names the stateless daemon and
  orchestrator-owned state (#2130).
- Added: Principle V i18n requirement (owner, 2026-11-16; eslint-plugin-i18next).
- Added: Dependencies "latest stable" rule (owner, 2026-11-17).
- Added: Diff-coverage gate (80% blocking, mutants advisory; #1931).
- Added: Spec-driven workflow gate (spec-kit, /speckit-autopilot, PR title format).

## 3.1.0 (2026-12-10)

Version change: 3.0.0 -> 3.1.0 (MINOR: existing guidance materially expanded; #2327).

- Changed: Principle III's project-root (Default) exception now lets a Default session create,
  rename and delete a worktree through the application's tool server (`create_worktree`,
  `rename_worktree`, `delete_worktree`); a deletion still waits for the user's confirmation. A
  Default session still MUST NOT create, rename or remove a worktree by any other means, nor modify
  one in any other way. The base rule defers to the exception, and the rationale says why.
- Changed: the Isolation & lifecycle gate names creating, renaming and deleting worktrees through
  the tool server as part of the Default exception the integration tests must cover.

Dependent files checked:
  - ✅ .specify/templates/plan-template.md — Principle III check (line 48) does not restate the
       Default exception's verbs; no edit required.
  - ✅ .specify/templates/spec-template.md, tasks-template.md, checklist-template.md — no
       restatement of the Default exception; no edit required.
  - ✅ docs/user-guide/agent-tools.md — says a session in the project folder can rename and
       delete worktrees, with the delete dialog.
  - ✅ crates/micold-core/src/mcp/policy.rs — the Default refusal and its Principle III message
       removed.
  - ✅ crates/micold-core/src/mcp/tools.rs — the `rename_worktree`, `delete_worktree` and
       `create_worktree` descriptions no longer say a Default session is refused.

## 3.1.1 (2026-12-13)

Version change: 3.1.0 -> 3.1.1 (PATCH: wording only; #2491).

- Changed: Principle V and the Client technology constraint no longer name the retired iced
  framework; each says only that no other user interface framework may be introduced. What is
  required and what is permitted are unchanged: the TypeScript + React Native client stays the
  one user interface.

Dependent files checked:
  - ✅ .specify/templates/plan-template.md — its Principle V check names the React Native client,
       not iced; no edit required.
  - ✅ CLAUDE.md — the `mise run test-core` bullet no longer names iced.

## 4.0.0 (2026-12-13)

Version change: 3.1.1 -> 4.0.0 (MAJOR: Principle IV redefined; #2502, split from #2492).

- Changed: Principle IV "Local-First Storage" (local mode MUST work fully offline on one machine)
  becomes "Kubernetes Runtime, User-Owned Data". Owner decision 2026-12-13: Kubernetes is the
  only runtime; the orchestrator and every daemon run as pods; the local setup is the kind stack.
  Each daemon in its own pod; no host, container sandbox, SSH, sidecar or loopback runtime. State
  lives in the user's cluster (files on a persistent volume, or PostgreSQL); the kind stack needs
  no service outside it. Data ownership and opt-in transmission are kept, with "off-device"
  becoming "outside the user's cluster". Removing a mode the principle guaranteed is
  backward-incompatible, hence MAJOR.
- Changed: the Persistence constraint drops the SQLite, no-server local mode; V's rationale and
  VI's first line now name the kind stack and pods.

Dependent files checked:
  - ✅ .specify/templates/plan-template.md — Principle IV check rewritten.
  - ✅ .claude/skills/speckit-autopilot/rubrics/plan.md, rubrics/conformance.md — Principle IV
       lines rewritten.
  - ✅ .specify/templates/spec-template.md, tasks-template.md — no Principle IV restatement.
  - ⚠ docs/, README.md — still describe local and sidecar modes; updated by #2492's removal
       milestones (FR-015), not here.
  - ⚠ deploy/helm/micold/values.yaml (`daemons.mode: sidecar` default) and the host, container,
       SSH and loopback code paths — not yet conforming; removed by #2492's milestones, which
       start only after this amendment merges (FR-016, A6).

## 4.1.0 (2026-12-23)

Version change: 4.0.0 -> 4.1.0 (MINOR: existing guidance materially expanded; #2850). Approved by
jaro, 2026-12-22 15:54 UTC.

- Changed: Principle I's end-to-end rule now says what counts. A real orchestrator with a real daemon
  over real sockets is end to end without a cluster; a kind test is required only for a fault in
  Kubernetes behaviour, an image or the chart. Every fix and milestone still ships with an end-to-end
  test, and a fake still may not hide whether the real component works.
- Changed: Principle I's rationale says why the cluster is kept for what only a cluster can show.

Dependent files checked:
  - ✅ docs/development/kube-e2e.md, docs/development/ci-pipeline.md, CONTRIBUTING.md — state the rule
       and how a kind check is declared.
  - ✅ .specify/templates/ — no restatement of the end-to-end rule; no edit required.

## 4.2.0 (2026-12-23)

Version change: 4.1.0 -> 4.2.0 (MINOR: a principle is added; #2913). Approved by jaro, 2026-12-23:
"update also constitution", on the restructure they approved the same day.

- Added: Principle IX, Standard, Domain-Named Layout: the standard top-level layout, code grouped by
  product domain (screaming architecture), cluster installs declared in one helmfile, and real
  environment values kept out of a chart's `ci/` folder.
- Why: modules were listed flat or grouped by technical layer, and each kind setup installed charts
  with its own script commands.

Dependent files checked:
  - ✅ .specify/templates/ — no restatement of the repository layout; no edit required.
  - ⚠ crates/, apps/client/src — not yet grouped by domain; moved by #2914.

## 4.3.0 (2026-12-23)

Version change: 4.2.0 -> 4.3.0 (MINOR: one more named operation permitted, as in 1.7.0; #2600).
Approval: the owner chose "Amend it in this PR" on the decision card "Amend the constitution so a
Default session may call adopt_worktree?", 2026-12-23T14:41Z, as relayed by the orchestrator. It takes
effect when the pull request that carries it merges.

- Changed: Principle III's exception for a Default session also names the MCP `adopt_worktree` tool,
  which gives a parent to a worktree that has none, always after the user confirms it in the
  application.
- Why: a worktree whose parent link is lost cannot be messaged, resumed or cleaned up by its owner,
  and nothing could record the link again. Ownership is per worktree, so its repair belongs to the
  application, on the user's order. A prompt that no setting skips keeps the decision with the user:
  a session can ask, only the user can order.
- Kept: a session outside `default` may not adopt, and a worktree with a live parent keeps it.

Dependent files checked:
  - ✅ .specify/templates/ — no restatement of the Default exception's verbs; no edit required.
  - ✅ specs/1857-worktree-parent/ — FR-004, FR-018, plan.md *BUG-2600* (constitution re-check).
  - ✅ specs/2414-stored-role-and-depth/, specs/2286-coordinator-m1-depth/ — depth moves on adoption.
  - ✅ docs/user-guide/agent-tools.md, .claude/skills/coordinator/ — updated in the same change.
