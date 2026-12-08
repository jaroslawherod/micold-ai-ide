# Tasks: Set a project's git author from the web client

**Input**: `specs/2261-project-git-author-web/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests**: mandatory (Constitution I): each test task is written red before the code it covers.

Format: `[ID] [P?] [Story] description with file path`. `[P]` = different file, no dependency.

## Phase 1: Setup

- [x] T001 [P] Add the 12 catalog keys `settings.orchestratorProjects.git.{title,hint,current,none,name,email,save,clear,nameRequired,nameInvalid,emailRequired,emailInvalid}` to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json` (texts per `contracts/git-author-form.md`; `catalog.test.ts` proves parity, SC-004, FR-006)

## Phase 2: Foundational

- [x] T002 [P] Write red unit tests for `validateGitAuthor` (in `apps/client/tests/settings/gitAuthor.unit.test.ts`): both empty = clear, name required, name control character, email required, email invalid forms, trimming, name checked before email (FR-003, FR-004)
- [x] T003 Implement `validateGitAuthor` (no `formatGitAuthor`: the status line uses the catalog's `current` key) in `apps/client/src/features/settings/gitAuthor.ts` per `contracts/git-author-form.md` until T002 is green

## Phase 3: User Story 1 - Set a project's git author (P1) 🎯 MVP

- [x] T004 [P] [US1] Write red jest component tests in `apps/client/tests/settings/gitAuthor.test.tsx` (`openSettings` + mock, pattern `orchestratorProjects.test.tsx`): row with and without author, set, change, clear (button and both-empty Save), the update patch is exactly `{ gitIdentity }`, failure keeps typed text and shows the translated alert, labels name the project, Polish render, drafts re-seed after a successful save, zero `updateProject` calls on each refusal (FR-001, 002, 004, 005, 006, 007, 009; SC-003)
- [x] T005 [P] [US1] Add a jest case in `apps/client/tests/settings/gitAuthor.mock.test.ts` proving the mock's `updateProject` sets, clears (`null`) and keeps (absent) `gitIdentity`; change `packages/protocol/src/mock/index.ts:934` only if it fails (FR-010)
- [x] T006 [US1] Create `apps/client/src/features/settings/GitAuthorEditor.tsx` per plan *Design*: name and email `TextInput`s, Save and Clear buttons, field error `Text accessibilityRole="alert"`, drafts re-seeded by an effect on `author?.name` and `author?.email` (not a `key` remount) (FR-002, FR-003, FR-004, FR-007)
- [x] T007 [US1] Wire it into `apps/client/src/features/settings/OrchestratorProjects.tsx`: render `GitAuthorEditor` after `EnvAllowlistEditor` with `onSave={(author, after) => update(p.identity, { gitIdentity: author }, after)}`, and add the status line showing `settings.orchestratorProjects.git.current` or `.none` from `p.gitIdentity` (FR-001, FR-005, FR-007)
- [x] T008 [US1] Run `cd apps/client && npm test -- gitAuthor catalog orchestratorProjects`: T002, T004, T005 green

## Phase 4: User Story 2 - Refuse an invalid author before saving (P2)

Delivered by T002-T008: the refusals live in `validateGitAuthor` and the editor, and are asserted by T002 and T004 (SC-003). No separate tasks.

## Phase 5: User Story 3 - Sessions commit as the configured author (P1)

- [x] T009 [US3] Write the kind e2e `crates/micold-e2e/tests/tokens/git_author.rs` per `contracts/e2e-git-author.md` (precondition via `git -C <location path> config --get`, `rm -f` of both result files, set author via `update_project` keyed `support::IDENTITY`, terminal session commit, poll `/tmp/git-author-1`, clear, second session refused with `MICOLD_GIT_IDENTITY_MISSING`, typed lines write a temp file then `mv`, drop guard in the `mcp_structured.rs:87-103` `Ending` shape) (assert per contract steps 2–4) (FR-008, SC-002)
- [x] T010 [US3] Register `mod git_author;` in `crates/micold-e2e/tests/tokens/main.rs` and compile it with `mise run check` (the kind run itself happens in CI's `kube-e2e` job; `scripts/e2e-kind.sh` needs no change)

## Phase 6: Polish and cross-cutting

- [x] T011 [P] Add the *Git author* bullet to *Projects* in `docs/user-guide/orchestrator-mode.md` (Constitution VII, CI user-guide gate)
- [x] T012 [P] Name `tokens::git_author` in `docs/development/kube-e2e.md`
- [ ] T013 Run `mise run gate`; walk quickstart §B in the web client and record the result (SC-001, SC-005)

## Dependencies and order

T001 before T004 (catalog keys), T002 before T003, T003 before T006, T004 and T005 before T006 and T007, T006 before T007, T007 before T008. T009 before T010. T009 and T010 are independent of T001-T008 and may run beside them. T011-T013 last.

## Implementation Strategy

One milestone: the feature is small (one component, one helper, one e2e file, two doc lines), and the web form without the e2e, or the reverse, would leave a half-proven feature on `main`. Order red tests first within each phase.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Git author form and kind e2e 🎯 MVP

- **Tasks**: T001–T013
- **Deliverable**: Settings > Projects shows each project's git author and lets the operator set, change and clear it with field-level validation, and a kind e2e proves a session commits as that author and refuses to commit once it is cleared.
- **Satisfies**: US1 acceptance scenarios 1–3; US2 acceptance scenarios 1–4; US3 acceptance scenarios 1–2; FR-001–FR-010; SC-001–SC-005
- **Verify**: `cd apps/client && npm test -- gitAuthor`; `MICOLD_E2E_SUITES=tokens scripts/e2e-kind.sh` (CI job `kube-e2e`); quickstart §B
- **Depends on**: —
- **Tier**: full
