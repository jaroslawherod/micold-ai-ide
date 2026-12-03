# Implementation Plan: Web client: check a repository's git changes

**Branch**: `claude/project-thread-az58fd` | **Date**: 2026-12-03 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2098-web-changes-view/spec.md`

## Summary

Two read requests, relayed like #2061 M4c1's `review_status`, serve the desktop Changes view's data to
the web client: `list_changes` (branch, base, ahead/behind, changed files) and `file_diff` (one file's
unified hunks). The daemon that owns the checkout answers them from `micold_core::review`
(`GitCli::review_base`, `change_list`, `file_diff`; no new parsing), the orchestrator relays them,
and the web client gets a Changes view (header, file list, diff, Refresh) reached from each location
row. Milestones (cut in tasks.md: M1a, M1b, M2, M3): M1 backend (core additions, daemon messages and handler, orchestrator relay,
client API, protocol bump, generated types, `packages/protocol`), M2 web client (view, i18n en+pl,
docs, jest and stack e2e). Mechanism and rejected alternatives: [research.md](research.md).

## Technical Context

**Language/Version**: Rust (workspace toolchain) for core, daemon, orchestrator; TypeScript ~5.9 with
React 19 / React Native Web 0.21 / Expo for `apps/client` and `packages/protocol`.

**Primary Dependencies**: existing only: serde, postcard (daemon protocol), schemars (client API
schema, `scripts/api-types.sh`), tokio, `micold_core::review` (`changes.rs`, `diff.rs`, `git.rs`,
`base.rs`), react-native-paper, `@formatjs/intl`. No new crate or npm package (nothing to version-check).

**Storage**: none. Reads only; nothing persisted, nothing cached on the orchestrator.

**Testing**: `cargo test -p micold-core` (new mapping tests for `mode_only` and `Untracked`, ahead/behind units, the no-commit fixture test, fixture repos as the
`review` tests build them); `cargo test -p micold-daemon` (`tests/orchestrator/ws_changes.rs` over a
real socket on a fixture repository, as `ws_github.rs` does); `packages/protocol` jest (mock + real
API); `apps/client` jest + Testing Library; Playwright `e2e/stack/changes.spec.ts` in Chromium,
Firefox, WebKit; `mise run gate` before every push (cloud fallback `scripts/gate.sh`).

**Target Platform**: Linux daemons and orchestrator; web client in current Chromium, Firefox, Safari.

**Project Type**: web client + Rust service (daemon and orchestrator in `micold-daemon`).

**Performance Goals**: list within 3 s for up to 500 changed files (SC-001), diff within 2 s (SC-002):
one `git` read set per request, run on `spawn_blocking`, under the existing 20 s `READ_TIMEOUT`.

**Constraints**: a read never writes (read-only git through `run_read`, R4; proved by the SC-005
hash test); list capped at 1000 files (FR-004a); too-large diff only on `force_large`; every view string in
the en and pl catalogs, one key per refusal reason (FR-009, SC-004).

**Scale/Scope**: 2 client-API request kinds, 2 daemon messages and results, 1 daemon module, 1
client screen with 3 parts; about 800 lines per milestone.

## Constitution Check

| Principle | Status |
|---|---|
| I Test-first | PASS. Each task is preceded by its failing test (tasks unit orders them): mapping (`mode_only`, `Untracked`) and ahead/behind units and the no-commit fixture test in core, socket tests for each refusal, jest for each view state. |
| II Multi-session | PASS. Reads are stateless per request; nothing shared between tabs or locations; the header and list come from one handler call (FR-002); a diff reads the file's current state. |
| III Worktree integration | PASS. Addressed by the project's catalog worktree (or root "Default"); the daemon resolves the directory itself, never from a client path; no manual git step. |
| IV Local-first storage | PASS. Read-only, no new persistence, no remote service: local mode answers from the local daemon; the orchestrator relay exists only in the opt-in network deployment. |
| V TS + RN client, Rust core | PASS. Client types generated from the Rust schema (`api-types`); parsing stays in `micold-core`; wire enums make binary/too-large/unknown-base unrepresentable as text. |
| VI Linux daemons, web reach | PASS. Stack e2e in three browsers; keyboard selection; narrow-layout check. |
| VII Documentation | PASS. `docs/user-guide/web-client.md` section in M2; `docs/daemon.md` request note in M1 with the requests. |
| VIII Reusable UI | PASS. `DiffView` and `ChangedFileList` go in `src/components/` with typed props, themed, reused by #2061 M5; the badge reuses `ReviewBadges`. |

No violations; Complexity Tracking empty. Re-checked after Phase 1: unchanged.

## Requirement map

| FR | Where |
|---|---|
| FR-001, FR-002, FR-003, FR-004a | [contracts/changes-ws.md](contracts/changes-ws.md) `list_changes`; [data-model.md](data-model.md) ChangeList, ChangedFile; daemon `change_reads::list_changes` over `review_base` + `change_list` + `ahead_behind` (new) |
| FR-004, FR-005 | contracts `file_diff`; data-model FileDiff; daemon `change_reads::file_diff` over `GitCli::file_diff` |
| FR-006 | contracts *Refusals*; orchestrator `directory.rs` relay + `ws.rs`; `classify.rs` marks both Read; daemon handler never writes (R4) |
| FR-007, FR-008, FR-009 | M2: `features/changes/ChangesView.tsx`, `components/DiffView.tsx`, `components/ChangedFileList.tsx`, en/pl keys |
| FR-010 | Out of scope; nothing planned |
| SC-001 to SC-003 | M1 fixture test against `git status` / `--numstat`; M2 stack e2e timing |
| SC-004 | `catalog` key-parity test already in the client; new keys covered by it |
| SC-005 | M1 test hashing the fixture's `.git` and tree before and after both reads |

## Project Structure

### Documentation (this feature)

```text
specs/2098-web-changes-view/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/changes-ws.md
└── tasks.md   # tasks unit
```

### Source Code

```text
crates/micold-core/src/review/git.rs            # + GitCli::ahead_behind, unborn-HEAD list, merge-base on run_read
crates/micold-core/src/protocol/messages.rs     # + ClientMsg::{ChangeList, ChangeDiff}, OperationResult::{ChangeList, ChangeDiff}, row types
crates/micold-core/src/protocol/version.rs      # 90 -> 91
crates/micold-core/src/client_api/messages.rs   # + RequestBody::{ListChanges, FileDiff}, ServerBody::{Changes, FileDiff}
crates/micold-core/src/client_api/classify.rs   # + KINDS, READ
crates/micold-daemon/src/change_reads.rs        # new: handlers (mapping core -> wire)
crates/micold-daemon/src/server.rs              # + dispatch arms beside ReviewStatus
crates/micold-daemon/src/orchestrator/{directory,ws}.rs  # + relay, mirroring review_status
crates/micold-daemon/tests/orchestrator/ws_changes.rs    # new
packages/protocol/src/{api,types}.ts, generated/, mock/, real/RealOrchestratorApi.ts
apps/client/src/features/changes/{ChangesView.tsx,useChanges.ts}
apps/client/src/components/{DiffView.tsx,ChangedFileList.tsx}
apps/client/src/i18n/{en,pl}.json ; apps/client/app/(app)/index.tsx ; LocationRow.tsx (entry)
apps/client/tests/changes/ ; apps/client/e2e/stack/changes.spec.ts
docs/user-guide/web-client.md
```

**Structure Decision**: extend the existing M4c1 read path rather than add a service; the client view
is a new feature folder plus two shared components.

## Milestones

| ID | Deliverable | Est. lines |
|---|---|---|
| M1 | Backend: core `ahead_behind` and wire mapping, daemon messages + handler, orchestrator relay, client API kinds, protocol 91, regenerated api-types, `packages/protocol` (types, mock, real) with tests. Independently testable over a socket and with the mock API. | ~800 |
| M2 | Client: `DiffView`, `ChangedFileList`, `ChangesView`, entry from location rows, Refresh and states, en+pl, jest, stack e2e, user-guide. | ~800 |

Tasks unit split M1 at the daemon/orchestrator boundary (M1a core + daemon, M1b relay + protocol package) and cut US3 (Refresh, failure states) out of M2 into M3.
