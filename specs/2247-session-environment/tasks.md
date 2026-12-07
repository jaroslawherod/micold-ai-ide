---
description: "Task list for #2247 Sessions in the daemon image get the autopilot toolchain"
---

# Tasks: Sessions in the daemon image get the autopilot toolchain

**Input**: `/specs/2247-session-environment/` (spec.md, plan.md, research.md, contracts/, quickstart.md)

**Tests**: MANDATORY (Constitution I). Each milestone's test tasks come first and are red on `main`, except T003, a characterization test that passes on `main` and pins the first-field parse.
**Documentation**: MANDATORY (Constitution VII). User-guide tasks sit in the milestone that ships the behaviour.
**Scope**: git identity is #2248 (D3): no task touches `preflight.sh`'s identity-check lines.

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup and Foundational

None: the extension seams (`scripts/image-binaries.list`, `preflight.sh`) already exist.

## Phase 2: User Story 2 - The autopilot toolchain is in the session image (P1) 🎯 MVP

**Independent test**: `scripts/image-smoke.sh` on the `daemon` target runs every `daemon` row; `scripts/tests/session-tool-list.test.sh` passes.

### Tests first (red on `main`)

- [x] T001 [P] [US2] Write `scripts/tests/session-tool-list.test.sh`: forward drift (fixed set `git gh jq python3 mise cargo uptime`, whole-word match on non-comment lines of each `scripts/autopilot/*.sh` and the names in `preflight.sh`'s `tools=(...)`/`tools+=` lines is a `session` row or on the allow-list with `rust-analyzer` and its reason), reverse drift (every `session` row has a match in some script), blank and comment-only rows skipped, a malformed `session` field (misspelt or misplaced) rejected; header states the tools outside the set. Red on `main`.
- [x] T002 [P] [US2] Extend `scripts/tests/image-smoke.test.sh`: a case where the stub image lacks `jq` and `image-smoke.sh` fails naming it; a three-field row (`<binary> daemon session`) is smoked.
- [x] T003 [P] [US2] Characterization (green on `main`, `image_binaries.rs:28` takes the first field): extend `crates/micold-daemon/tests/image_binaries.rs` so a three-field row and blank/comment rows still parse (first field only) and stay so after T004.
- [x] T006a [US2] Extend `scripts/tests/local-stack-session-probe.test.sh` (today it asserts only `claude --version`): the stub kubectl records the `kx uptime`, `kx jq --version`, `kx mise --version` calls and the probe fails when one fails. Red on `main`; precedes T006.

### Implementation

- [x] T004 [US2] Edit `scripts/image-binaries.list`: header reworded ("executables the daemon or a session starts by name", third field `session`); rows `jq daemon session`, `python3 daemon session`, `mise daemon session`, `uptime daemon session`, `cargo host session # through mise`; `git` and `gh` gain `session` (contracts/tool-list.md).
- [x] T005 [US2] Edit `Dockerfile.orchestrator` `daemon` stage: install `jq python3 procps`, the C toolchain mise's Rust needs, and `mise` from the shared pin (research R2/R3).
- [x] T006 [US2] Extend the `kx` block of `scripts/local-stack-session-probe.sh` with `kx uptime`, `kx jq --version`, `kx mise --version`; makes T006a green.
- [x] T007 [US2] Update the daemon-image paragraph of `docs/user-guide/kubernetes-daemons.md` (tools in the image, `cargo` through `mise`) and the matching paragraph of `docs/development/kube-e2e.md` (the `session` rows, drift test, probe checks).
- [x] T008 [US2] Run T001-T003 and T006a green, then `mise run e2e-kind` (builds the `daemon` target, runs `scripts/image-smoke.sh` on it at `scripts/e2e-kind.sh:146`, and the probe's `kx uptime`/`jq`/`mise` checks) and record the result in the PR. arm64 (spec edge case) is checked at release only: no per-PR arm64 build task; the PR states it. Covers SC-002. Cloud run: the kind e2e needs a container daemon and github.com, unreachable here; T001-T003 and T006a green locally, the e2e is left to CI (image job, e2e-kind).

## Phase 3: User Story 3 - A missing tool is one clear message (P2)

**Independent test**: `scripts/tests/preflight.test.sh` runs the real `preflight.sh` with a restricted `PATH`.

### Tests first (red on the M1 base)

- [ ] T009 [US3] Extend `scripts/tests/preflight.test.sh` (real script, stand-in `PATH`): three tools missing gives exactly three `missing tool` lines each with a hint, once, exit 1; `mise` missing with `cargo` present gives the `mise` line and no `mise.toml` trust line; `mise` present and `cargo` absent gives no `cargo` line; nothing missing prints `PREFLIGHT-OK`; a malformed `session` field is not a session row; a fixture list with a blank line and a `# ... session` comment line yields no required tool and no `missing tool` line. Identity cases untouched.

- [ ] T009a [US3] Extend `scripts/tests/session-tool-list.test.sh` (from T001): a `session` row with no hint-table entry in `preflight.sh` fails naming the tool (research R6). Red on the M1 base (no hint table yet); green after T010.
- [ ] T009b [US3] Extend `scripts/tests/local-stack-session-probe.test.sh`: the stub `kubectl exec daemon-0 -- preflight.sh` output with a `missing tool` line fails the probe; without one the probe passes. Red on the M1 base; precedes T011.

### Implementation

- [ ] T010 [US3] Edit the tools block of `scripts/autopilot/preflight.sh` only: read the `session` rows of `scripts/image-binaries.list` (resolved relative to the script), a hint table keyed by tool name (what needs it, install hint), `PREFLIGHT-FAILED` block with one line per tool, suppress the follow-on `mise.toml` and `cargo` problems (contracts/preflight-output.md).
- [ ] T011 [US3] Extend the probe (`scripts/local-stack-session-probe.sh`) to run `preflight.sh` in daemon-0 and assert no missing-tool line (identity and `gh auth status` lines may remain).
- [ ] T012 [US3] Docs: update the preflight mention at `.claude/skills/speckit-autopilot/SKILL.md:29` (one line per missing tool, `PREFLIGHT-OK`), and add a paragraph to the session-tools section of `docs/user-guide/kubernetes-daemons.md` (what a session needs, what the `missing tool` message looks like); this is the guide change CI's `scripts/check-user-guide-updated.sh` needs for the M2 PR. No `docs/development` page mentions preflight, so none changes.

## Dependencies and order

M1 (T001-T008, incl. T006a) then M2 (T009-T012, incl. T009a-b): M2 reads the `session` rows M1 adds. Within a milestone, tests precede implementation; T001-T003 are `[P]`.

## Implementation Strategy

MVP is M1 (image carries the tools, drift guarded). M2 adds the one-line-per-tool message. Each merges alone.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Session image tools, smoke and drift tests 🎯 MVP

- **Tasks**: T001–T006, T006a, T007, T008
- **Deliverable**: the `daemon` image carries `jq python3 mise uptime` (and `git`, `gh`), one shared `session`-tagged tool list is smoke-tested in the image, and a drift test fails when a `scripts/autopilot/*.sh` tool is missing from it.
- **Satisfies**: US2 acceptance scenarios 1 and 4 (scenario 2 completes in M2); FR-005, FR-006; SC-002
- **Verify**: `scripts/tests/session-tool-list.test.sh`, `scripts/tests/image-smoke.test.sh`, `scripts/build-lock.sh cargo test -p micold-daemon --test main image_binaries`; `scripts/tests/local-stack-session-probe.test.sh`; `mise run e2e-kind` (`image-smoke.sh` on the built `daemon` target and the probe's `kx uptime`/`jq`/`mise` checks); arm64 at release only
- **Depends on**: —
- **Tier**: full

### M2 — Preflight names every missing tool once

- **Tasks**: T009, T009a, T009b, T010–T012
- **Deliverable**: `preflight.sh` prints one `missing tool` line with an install hint per missing `session` tool, no follow-on problems, and `PREFLIGHT-OK` when nothing is missing; the daemon-image probe shows no missing-tool line.
- **Satisfies**: US2 acceptance scenario 2; US3 acceptance scenarios 1–3; FR-007; SC-003
- **Verify**: `scripts/tests/preflight.test.sh`, `scripts/tests/session-tool-list.test.sh`, `scripts/tests/local-stack-session-probe.test.sh`; `mise run e2e-kind` (probe runs `preflight.sh` in daemon-0 and shows no missing-tool line)
- **Depends on**: M1
- **Tier**: full
