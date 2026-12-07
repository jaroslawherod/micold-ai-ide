# Implementation Plan: Sessions in the daemon image get the autopilot toolchain

**Branch**: `claude/project-thread-sdbhwh` | **Date**: 2026-12-07 | **Spec**: [spec.md](spec.md) | **Issue**: #2247

## Summary

Scope after D3: the git identity moved to #2248 (spec *Out of Scope*); this plan has no identity milestone and does not touch `preflight.sh`'s identity-check lines. Two milestones, each shipping the end-to-end test that would have caught its gap:

- **M1 image tools**: extend `scripts/image-binaries.list` with a third `session` field, install `jq python3 procps mise` (plus the C toolchain `cargo` needs through mise) in the `daemon` stage of `Dockerfile.orchestrator`, reuse the basic image's pinned `mise` (one pin file, not two), and add the drift test.
- **M2 preflight message**: `preflight.sh` reads its tool set from the `session` rows and prints one line per missing tool with an install hint, suppressing follow-on problems.

## Technical Context

**Language/Version**: bash, Debian 12 bookworm packages, Rust 1.97 only for `image_binaries.rs`.
**Primary Dependencies**: none new. Touches `Dockerfile.orchestrator`, `scripts/image-binaries.list`, `scripts/autopilot/preflight.sh`, `scripts/tests/`.
**Storage**: none.
**Testing**: shell tests under `scripts/tests/`; `crates/micold-daemon/tests/image_binaries.rs`; `scripts/image-smoke.sh` on the daemon image; the kind probe's `kx` block.
**Target Platform**: Linux daemon image (amd64 and arm64); preflight also runs on a user's host (bash).
**Project Type**: scripts + container image.
**Constraints**: one tool list; no network at session start; no force-push.
**Scale/Scope**: image growth recorded in research R3.

## Constitution Check

*GATE passed before research; re-checked after design (no change).*

| Principle | Verdict | How |
|---|---|---|
| I. Test-First | PASS | Each milestone lists its failing test first (*Milestones*); `tasks.md` orders test tasks before code (`speckit-tdd-plan`). |
| II. Multi-Session | PASS (N/A) | No per-session state; tools are image-wide, read-only. |
| III. Worktree Integration | PASS (N/A) | No worktree behaviour changes. |
| IV. Local-First (NON-NEGOTIABLE) | PASS | Image tools need no network at run time; only the first `mise run` of a session does (spec *Assumptions*). The preflight makes no network call. |
| V. TS+RN client, Rust core | PASS (N/A) | No client or core change. |
| VI. Linux daemons, web reach | PASS | Linux image only; no web surface. |
| VII. Documentation | PASS | M1 updates the daemon-image paragraph of `docs/user-guide/kubernetes-daemons.md`; M2 the autopilot preflight mention. Doc tasks are in the milestone. |
| VIII. Reusable UI | PASS (N/A) | No UI. |

No violations: Complexity Tracking is empty.

## Requirement map

| Requirement | Where it lands | Contract |
|---|---|---|
| FR-001..FR-004, FR-009 | moved to #2248 | n/a |
| FR-005 | `Dockerfile.orchestrator` `daemon` stage installs `jq python3 procps` (apt) and `mise` (pinned binary, shared pin); `cargo` through `mise` (research R2) | contracts/tool-list.md |
| FR-006 | `scripts/image-binaries.list` third field `session`; `image-smoke.sh` unchanged for the second field; `image_binaries.rs` already reads the first word only; new drift test `scripts/tests/session-tool-list.test.sh` (extraction in contracts/tool-list.md) | contracts/tool-list.md |
| FR-007 | `preflight.sh` per-tool lines from the `session` rows with a hint table | contracts/preflight-output.md |
| FR-008 | No change (Out of Scope) | n/a |

## Project Structure

### Documentation (this feature)

```text
specs/2247-session-environment/
├── spec.md
├── plan.md
├── research.md
├── quickstart.md
├── contracts/
│   ├── tool-list.md
│   └── preflight-output.md
└── tasks.md            # next unit
```

### Source code (repository root)

```text
scripts/image-binaries.list                       # third field `session`, new rows
scripts/image-smoke.sh                            # behaviour unchanged (reads two fields)
scripts/autopilot/preflight.sh                    # list-driven tools, one line each (identity lines untouched, #2248)
scripts/tests/preflight.test.sh                   # new missing-tool expectations
scripts/tests/session-tool-list.test.sh           # new drift test
scripts/tests/image-smoke.test.sh                 # a stub image lacking jq
crates/micold-daemon/tests/image_binaries.rs      # three-field row still parses
Dockerfile.orchestrator                           # daemon stage: tools + mise
packaging/basic/mise.sha256                       # unchanged; read by the daemon stage too
scripts/local-stack-session-probe.sh              # kx block: uptime, jq, mise
docs/user-guide/kubernetes-daemons.md
```

**Structure Decision**: extend the existing seams (`image-binaries.list`, `preflight.sh`); add no module and no second list. Conflict note: #2248 also edits `preflight.sh` (identity lines) and may touch `scripts/local-stack-session-probe.sh`; this plan edits only the tools block of the former and the `kx` block of the latter.

## Milestones

Each milestone is one PR; a milestone's test is written first and is red on `main`.

### M1: image tools (US2; FR-005, FR-006)

- Test first: `scripts/tests/session-tool-list.test.sh` (drift, red on `main` because `jq`, `uptime` and others are not `session` rows); `scripts/tests/image-smoke.test.sh` gains a case where the stub image lacks `jq` and the smoke test must fail naming it; `image_binaries.rs` gets a case that a three-field row still parses; one more test line per reader: blank and comment-only rows are skipped by all three readers (`session-tool-list.test.sh`, `image_binaries.rs`, `preflight.test.sh`); a malformed `session` field (misspelt, or in the wrong position) is rejected by `session-tool-list.test.sh`, and for the preflight means not a session row (the tool is not required); `image_binaries.rs` reads only the first field, so it gets the blank and comment cases only.
- Change: `image-binaries.list` rows `jq daemon session`, `python3 daemon session`, `mise daemon session`, `uptime daemon session`, `cargo host session # through mise`, and `git`/`gh` gain `session`; header reworded (spec FR-006). `Dockerfile.orchestrator` installs `jq python3 procps` and the C toolchain mise's Rust needs, and `mise` from the shared pin.
- E2E: `scripts/image-smoke.sh` on the built `daemon` target (CI's existing image job), and the probe's existing `kx` block gains `kx uptime`, `kx jq --version`, `kx mise --version` so the kind stack proves the same.
- Docs: `docs/user-guide/kubernetes-daemons.md`.

### M2: preflight message (US3; FR-007)

- Test first: `scripts/tests/preflight.test.sh` cases run the real script with a stand-in `PATH`: three tools missing gives exactly three lines each with a hint; `mise` missing with `cargo` present gives the `mise` line and no `mise.toml` trust line; `mise` present and `cargo` absent gives no `cargo` line; nothing missing prints `PREFLIGHT-OK`. The identity cases stay as they are for #2248 to change.
- Change: `preflight.sh` reads the `session` rows (the script resolves the list relative to its own path); the missing-tool block only.
- E2E: the shell test above is the end-to-end run (the real script, a restricted `PATH`); plus the probe runs `preflight.sh` in daemon-0 and asserts no missing-tool line (identity and `gh auth status` lines may remain: #2248, #2126).
- Docs: `.claude/skills/speckit-autopilot` preflight mention and a `docs/development` note if one exists (task finds it).

## Test strategy

| Requirement | Layer |
|---|---|
| FR-005, FR-006 | `image-smoke.test.sh` (stub runtime), `session-tool-list.test.sh`, `image_binaries.rs`, CI image smoke, kind probe `kx` |
| FR-007 | `preflight.test.sh` (real script, stand-in `PATH`) |
| Geometry gates, quickstart visual pass | not applicable: no UI |

## Complexity Tracking

None.
