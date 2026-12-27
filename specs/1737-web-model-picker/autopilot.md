# Autopilot ledger — #1737 web-model-picker

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #1737 (rewritten at triage 2026-12-07): model picker in the web structured-session composer, beside the effort and permission-mode chips; related #2250 covers the same gap (reference it, do not duplicate). labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1737
- **Worktree branch**: feat/1737_triage-web-composer
- **Started**: 2026-12-08
- **Phase**: milestones
- **Next step**: after the design PR #2353 merges: milestone M1 (T001–T012). Tasks done: analyze fixed (C1–C3, C5–C10), tasks review 2 rounds CLEAN, checklist all ticked, specs-only gate green. Design re-reviewed at the rebased head under scope 2353 (2026-12-10): spec MINOR-only, plan CLEAN, tasks CHANGES then MINOR-only (protocol version is now `N` = next free when M2 starts; 2349 also claims 110).

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2353 | design (spec, plan, tasks) | open | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | revised, see *M1 as built* | full | `transcript_opened.models`/`resolved_model`, `transcript_models` push, chip lists the agent's models and shows family + version | #2889 | merged (bfb98e50f) |
| M2 | T013–T020 | full | `create_session.model` stored before first launch (wire N) | this PR (one PR for M2–M5, asked by the coordinator) | built; Playwright not run locally (no browser libs), CI runs it |
| M3 | T021–T033 | full | composer model chip with listed models, refusals, markers, two clients | this PR (one PR for M2–M5, asked by the coordinator) | built; Playwright not run locally (no browser libs), CI runs it |
| M4 | T034–T041 | full | **Other model…** typed name with client validation | this PR (one PR for M2–M5, asked by the coordinator) | built; Playwright not run locally (no browser libs), CI runs it |
| M5 | T042–T045 | light | New session dialog model choice | this PR (one PR for M2–M5, asked by the coordinator) | built; Playwright not run locally (no browser libs), CI runs it |

## M2–M5 as built (one PR)

Done together: `provider` on the session row; client-API entries `model_changed`/`model_refused` (+ `model` on the refused one); `create_session.model` with `SessionCreate.model` and protocol 124 → 125 (`MODEL_AT_CREATE_PROTOCOL_VERSION`; refused `invalid_model`, `not_structured`, `daemon_outdated`); `modelValues`/`validateModelName`/`shortcutModels` in `@micold/protocol`; the composer chip's list (agent's list, else the provider's shortcuts) with **Other model…** (`TextEntryDialog`, `ModelNameDialog`); markers in the transcript; the New session dialog's Model field; mock `refuse-me`. ACP is out (#2740). Not done: the stack fake CLI's `--model` report and the `e2e/stack` cases (T032, the stack parts of T040/T044), and the option `description` second line of `ChoiceChip` (T023, Paper's `Menu.Item` has none). Verified: core/daemon Rust tests, protocol and client Jest; the Playwright cases in `composer.spec.ts` and `new-session-picker.spec.ts` are unrun here (the browser lacks `libglib`).

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Which issue owns the model picker, #1737 or #2250? | #1737; #2250 closed as duplicate when this merges | agent-resolved | spec.md#Context (issue body asks to decide; #1737 is the triaged parent-linked issue) |
| D2 | spec | Is #1736 (read-only viewers) a blocker? | No: the picker follows the chips' existing enable rule | agent-resolved | spec.md#Context, Composer.tsx EffortChip `enabled` |
| D3 | clarify | Model choice in the web New session dialog (FR-012)? | In this feature; #2250 closes with it (SC-005) | user | Open escalation Q1, answered 2026-12-09 |
| D4 | clarify | `/model` in the web composer (FR-013)? | Left out; `/model` and `/effort` together in follow-up #2333 | user | Open escalation Q2, answered 2026-12-09 |
| D5 | clarify | Dialog options and refusal at first launch? | Shortcut names + typed name; daemon's existing stored-choice handling, shown as FR-006 | agent-resolved | spec.md#Clarifications, NewSessionDialog.tsx:22-90 |
| D6 | tasks | Plan's composer milestone (M3) had ~21 tasks: split? | Yes: typed name split off as M4, dialog becomes M5; plan Delivery updated | agent-resolved | milestones.md rule 3; plan.md#Delivery |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 845ccc4a320ed247744762ab96a3c83ef2714a83 | 6cd2a4e130276218bd03359e745338cca147f9c5:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 1 MAJOR, 3 MINOR |
| Spec | 2 | fix diff | 845ccc4a320ed247744762ab96a3c83ef2714a83 | 4e318dc04a88a90bdada3d331b36b7e6845ac2f6:845ccc4a320ed247744762ab96a3c83ef2714a83 | CLEAN |
| Plan | 1 | design | 11cee66b5c37f38245e4a2eee64ef5526895d5fc | 296852cbb59e22a88a8bcd5afff9267cef6d414f:6f543d1031e586aeaa237174d0ac0c159632bf94 | CHANGES: 2 MAJOR, 2 MINOR (all fixed) |
| Plan | 2 | design | 11cee66b5c37f38245e4a2eee64ef5526895d5fc | 3445af28765dccbbfd25409ab57bc3338f79e144:11cee66b5c37f38245e4a2eee64ef5526895d5fc | CLEAN |
| Tasks | 1 | tasks.md, plan.md | b7bd6b4808dc3971c1a103b30b3ab62dceda7a11 | d47c0ab6998b0ecaa0f14aa9057ff59b613af0fa:b7bd6b4808dc3971c1a103b30b3ab62dceda7a11 | CHANGES: 2 MAJOR, 3 MINOR (F1, F2, F4, F5 fixed; F3 partly) |
| Tasks | 2 | design | 61681c0b819f7898a0ce0bcf43c26e1a8f9b362f | cc66d4cce55d3b75a08887437882993ef0b1eaa2:61681c0b819f7898a0ce0bcf43c26e1a8f9b362f | CLEAN |
| Spec | 1 | 2353 | 5409efce85a4d5f2cdc6939242b4f014b22a636b | 474b4d0c1da27e78f34128af3559414726d84ea8:89812ac9006e76c4724e16ca06ba1161c25459c7 | MINOR-ONLY: 1 MINOR (FR-014 wrap, fixed) |
| Plan | 1 | 2353 | 5409efce85a4d5f2cdc6939242b4f014b22a636b | 474b4d0c1da27e78f34128af3559414726d84ea8:89812ac9006e76c4724e16ca06ba1161c25459c7 | CLEAN |
| Tasks | 1 | 2353 | 5409efce85a4d5f2cdc6939242b4f014b22a636b | 474b4d0c1da27e78f34128af3559414726d84ea8:89812ac9006e76c4724e16ca06ba1161c25459c7 | CHANGES: 1 MAJOR (protocol 110 collides with 2349; fixed) |
| Tasks | 2 | 2353 | 5409efce85a4d5f2cdc6939242b4f014b22a636b | 9e600e1e0d61dd2807876e0dc222aeb98d1a1cf2:3aa59c2d5b2ac291e8282dc9066ee8add91d1830 | MINOR-ONLY: 2 MINOR (fixed) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| tasks | Tasks 1 | F3 MINOR: split T010, T011, T019 into test and code tasks | Partly: T011's `[P]` dropped (it depends on T010); the test-then-code order is stated in each task, and splitting would renumber all later tasks for a MINOR |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- #2333: web composer `/model` and `/effort` as app commands (FR-013, D4).


## M1 as built (PR #2889) and the handoff to M2

The tasks.md M1 was rebased on #2344, which already delivered `set_model`, row `model`, the chip,
refusal display and docs. M1 built instead (user asks of 2026-12-23): the agent's model list and the
resolved model id on the transcript, and the version display.

- Core `client_api/models.rs` (`ReportedModelRow`, `ModelTracker`); `TranscriptOpened.models` +
  `resolved_model`; push `transcript_models` (named like `transcript_commands`, not `models_reported`).
- Resolved id: `system/init` `model` and an accepted `set_model` (`ModelChanged`). No ACP (specs/2740
  only); rows are provider-neutral so an ACP backend can fill them.
- Client: `formatModelId` (`apps/client/src/features/transcript/modelName.ts`) parses
  `claude-<family>-<major>-<minor>[-date]` into "Sonnet 5.5" with no model table; an unparsable id is
  shown raw. `ModelChip` takes `models` and `resolved`; `stream.ts` holds both.

### M2 tasks (not started; the user chose "all remaining pieces")

Branch from main after #2889 merges. Each starts as a failing test (Constitution I); use
`contracts/model-ws.md` and the original T-numbers in `tasks.md` as the detail.

1. `provider` on the session row (`Session.provider`, the id `list_providers` uses; T001, T004, T005,
   T007, T010): core + orchestrator row fill, TS type/wire/mock; a chip shows only for Claude Code.
2. `model_changed` / `model_refused` transcript entries (T001, T002, T006, T010, T011): `EntryKind`
   variants, `ContentEntry.model`, `content::entries` mapping of `StructuredEvent::ModelChanged` /
   `ModelRefused` (text = resolved model / the reason, `model` = the refused name), transcript view
   markers, i18n keys (`en.json`, `pl.json`).
3. `create_session.model` with the protocol bump (T013–T020): `SessionCreate.model` on the daemon wire
   (postcard, not self-describing: take the next free `PROTOCOL_VERSION` when starting, 110 was
   claimed by #2349; add `MODEL_AT_CREATE_PROTOCOL_VERSION` and the `daemon_outdated` check for a
   non-Default model), `invalid_model` / `not_structured` refusals, stored before the first launch.
4. "Other model…" typed name (T034–T041): shared `components/TextEntryDialog.tsx`, client validation
   mirroring `ModelName::parse` (non-empty, no spaces, no leading `-`, at most 128 bytes via
   `TextEncoder`), then `setModel`.
5. Model choice in the New session dialog (T042–T045): shared `SelectField`, sends `create_session.model`.
6. Playwright e2e for the picker (mock backend: pick from the list, refused `refuse-me`, typed name,
   two clients; chromium, firefox, webkit) plus one stack e2e; add the mock's `refuse-me` model and
   a `provider: "claude_code"` row (T011).
7. Docs: `docs/user-guide/web-client.md` (typed name, dialog choice, `create_session.model`); close
   #2250 as a duplicate when M2 merges (SC-005).

Verify with `mise run check`, `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator
ws_structured`, `pnpm --filter @micold/client test`, `mise run api-types`. Do not run the workspace
test run; CI is the gate.
