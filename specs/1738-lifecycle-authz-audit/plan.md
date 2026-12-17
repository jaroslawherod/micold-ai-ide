# Implementation Plan: Audit of worktree and session lifecycle commands

**Branch**: `feat/1738_triage-web-lifecycle` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1738-lifecycle-authz-audit/spec.md` (clarified;
decisions D1-D10 in [autopilot.md](autopilot.md)).

## Summary

The orchestrator's `/api/ws` connection (`crates/micold-daemon/src/orchestrator/ws.rs`) already
refuses a viewer every write request, the four lifecycle ones included, with
`error {code:"forbidden"}` (#1736: `Access::Write if !authz::may_change(role)`), then applies the
daemon-visibility rule. This feature leaves those rules as they are and writes one audit row per
`create_worktree`, `create_session`, `end_session` and `restart_task` request with actor, action,
target and outcome, including the refusals. A new pure module `lifecycle.rs` maps a request to its
action, target and detail; the row goes through the directory's `TokenService::audit`, as project
deletion does. The worktree create is moved to a detached task so its outcome is still learned and
audited after the socket closes (D5). Server-only; no client change. Rescoped by D10 (the role rule
is #1736's).

## Technical Context

**Language/Version**: Rust (workspace toolchain, `rust-toolchain.toml`)

**Primary Dependencies**: tokio, tokio-tungstenite, sqlx (existing); no new crate

**Storage**: the orchestrator's existing audit table (`SqlAuditStore`); no schema change

**Testing**: `cargo test` via `scripts/build-lock.sh`: unit tests in `lifecycle.rs`; integration suite `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs` on the
existing `ws_support::Api` harness with a linked daemon and a SQLite store

**Target Platform**: Linux orchestrator

**Project Type**: web service (orchestrator) inside the Rust workspace

**Performance Goals**: one extra audit append per lifecycle request (rare, user-driven); no
change to other requests

**Constraints**: an audit failure never changes the reply or undoes the command (FR-007); no
prompt or typed text in a row (FR-006); exactly one row per request (SC-003)

**Scale/Scope**: 4 request kinds; ~3 source files changed (`ws.rs`, `tokens.rs`, `mod.rs`), 1 new module, 1 new test suite, 1 doc

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- [x] **I. Test-First**: PASS. Each behaviour starts as a failing test: lifecycle
  mapping (unit), each quickstart scenario (integration), including the socket-close
  create and the no-prompt rule.
- [x] **II. Multi-Session Support**: PASS. No session state added; the rule and the row are per
  request.
- [x] **III. Worktree Integration**: PASS. Worktree creation still goes through the daemon; only
  who may ask and the record change.
- [x] **IV. Local-First Storage**: PASS. Rows go in the orchestrator's existing store (SQLite by
  default); nothing new leaves the machine.
- [x] **V. TS + RN client, Rust core**: PASS. Server-side Rust only; wire types unchanged, so no
  generated-type change.
- [x] **VI. Linux daemons, web reach**: PASS. Decided by the orchestrator, identical for every
  browser (spec edge case).
- [x] **VII. Documentation**: PASS. `docs/user-guide/orchestrator-mode.md` audit paragraph
  updated in the same change (research R6); its roles text already covers the refusal (#1736).
- [x] **VIII. Reusable UI**: N/A. No UI change.

Post-design re-check: unchanged, all PASS.

## Design

1. **Role and visibility rules (not changed)**: `authz::may_change` and `classify` as on `main`
   (#1736); the audit observes them. In `Connection::request`, the `Access::Write if
   !authz::may_change(..)` arm, for `Some(cmd) = LifecycleCommand::of(&request.body)`, writes
   `Refused{by: Role}` before returning the `forbidden` reply, which stays byte-for-byte as today.
2. **Lifecycle mapping** (R5, [data-model.md](data-model.md)): new
   `crates/micold-daemon/src/orchestrator/lifecycle.rs`: `LifecycleCommand::of`, `action`,
   `target(started)`, `Outcome::detail`, `actor`; registered in `orchestrator/mod.rs`.
3. **Audit write** (R2, R4): `Connection` builds a `LifecycleAudit` (the directory's
   `Arc<TokenService>` plus `lifecycle::actor(user, role)`) per lifecycle request and awaits
   `write`, which runs `TokenService::audit` in `spawn_blocking`; with no token store it logs at
   `debug`. Called at each outcome point: role refusal, visibility
   refusal (and a failed daemon list, as `failed reason=internal`), busy, and after each of the
   four directory calls (`ok`, or `failed` with the `ApiError`'s `reason`, else its `code`) before its
   `?`.
4. **Create outlives its socket** (R3): the `CreateWorktree` arm spawns the create with
   `tokio::spawn`, moving in its own `LifecycleAudit` and an armed `AuditGuard` (reply to sink,
   `guard.write(outcome)`; dropped unwritten, the guard writes `failed reason=outcome_unknown` from
   a `std::thread::spawn` thread) and puts a waiter on the `JoinHandle` into `terminals.creates`, so the
   busy limit is unchanged and a socket close aborts only the waiter. The `creates` field doc changes
   accordingly.
5. **Docs** (R6): `docs/user-guide/orchestrator-mode.md`, audit paragraph.

## Test layers

| Requirement | Layer | Test |
|---|---|---|
| FR-001..FR-004 | none | satisfied by #1736 (its own tests); `ws_lifecycle` only checks that the `forbidden` reply is unchanged while its row is written |
| FR-005, SC-003 | unit + integration | `lifecycle` target/detail per command and outcome; `ws_lifecycle` one row per request: ok, refused (role, visibility, busy), failed, socket closed mid-create |
| FR-005 (guard) | unit | `lifecycle`: an armed `AuditGuard` dropped inside a tokio runtime leaves exactly one `outcome_unknown` row; a written one leaves none extra |
| FR-006, SC-004 | unit + integration | `LifecycleCommand::of` ignores `prompt`; `ws_lifecycle` start with a prompt, no row contains it |
| FR-007 | integration | `ws_lifecycle`: the audit append fails (the seed of `start_with_tokens` installs a `BEFORE INSERT` trigger on `audit_log` that raises, which the orchestrator's start does not undo: sqlx applies only unrecorded migrations; tasks.md T009); reply and worktree/session unchanged; the warn line is `TokenService::audit`'s existing one |
| FR-008 | unit + integration | `lifecycle::actor` with and without a user (`client:<role>` fallback); `ws_lifecycle` rows name `user:test-user` |

Details and alternatives: [research.md](research.md). Wire and row format:
[contracts/lifecycle-audit.md](contracts/lifecycle-audit.md). Validation:
[quickstart.md](quickstart.md).

## Risks

- The role gate runs before `refuse_drive`; the audit call there must not change the reply or the
  order. A test asserts the `forbidden` reply of a viewer is identical with and without the audit.
- A detached create holds an `Arc` of the directory after the socket closes; it ends when the
  daemon answers or the link drops, so it is bounded by the link.

## Project Structure

### Documentation (this feature)

```text
specs/1738-lifecycle-authz-audit/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/lifecycle-audit.md
└── tasks.md             # tasks unit
```

### Source Code (repository root)

```text
crates/micold-daemon/src/orchestrator/
├── lifecycle.rs         # new: LifecycleCommand, Outcome, target/detail (unit tests)
├── mod.rs               # + mod lifecycle
├── tokens.rs            # audit() warn line made action-neutral
└── ws.rs                # audit calls at each outcome, lifecycle_actor, detached create
crates/micold-daemon/tests/orchestrator/
├── main.rs              # + mod ws_lifecycle
└── ws_lifecycle.rs      # new integration suite
docs/user-guide/orchestrator-mode.md
```

**Structure Decision**: all changes are in the existing orchestrator module of `micold-daemon`
and its `tests/orchestrator` suite; no new crate, no client change.

## Complexity Tracking

None.
