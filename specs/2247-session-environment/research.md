# Research: #2247 session environment

## R1: Where the identity is applied

- **Decision**: store the four environment pairs in `DaemonState::task_session_env` (`begin_task`), beside the git credential environment. `passed_env_for` is documented as "the one place" a shell, structured session and setup script take it from, so no spawn site changes.
- **Why**: the `WorkOrder` already carries `git_identity` (`work_order.rs:195`, built at 388 and 448) and the orchestrator re-hands the order on a resume (`directory.rs` ~1595), so restart and resume reuse the same path with no persistence.
- **Rejected**: (a) `git config --local user.*` in the worktree: writes config, loses to a repo-level value only by ordering, breaks FR-002 and SC-004. (b) `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_*`: config-level, so a repo-level value could still win and a mix is possible. (c) a global `~/.gitconfig` in a per-session HOME: the image HOME is shared by concurrent sessions (Principle II).
- **To confirm in the first task**: that app `SessionCreate`, MCP `create_session` and work-order sessions all reach `begin_task` in orchestrator mode; a daemon that does not take work orders (`takes_work_orders` false, the "older daemon" branch) gets no identity. If the audit shows a route that does not, the plan adds the identity to that route; an older daemon is documented as out of scope.

## R2: `cargo`: image or `mise`

- **Decision**: through `mise`. The repository's `mise.toml` pins `rust = stable` with components, the basic image already relies on that, and a toolchain in the image would drift from it. Cost: the first `mise run` needs network (spec *Assumptions*), and the C toolchain (`gcc libc6-dev make pkgconf`) must be in the image for linking.
- **Rejected**: `rustup` in the image (second source of truth for the version, about 1 GB); copying the builder's toolchain (glibc matches but components and version drift).
- **Preflight consequence**: `cargo` is a `host session` row; with `mise` present a missing `cargo` is not reported (spec US3.2).

## R3: Tools and versions (checked 2026-12-07)

- `jq`, `python3`, `procps` (`uptime`): Debian 12 apt packages, unpinned, like `git` and `gh` in the same RUN today; the base image digest is the pin.
- `mise`: reuse `packaging/basic/mise.sha256` (v2026.10.19, per-arch SHA-256) with the same download-and-verify step. The npm registry lists a newer release (2026.12.5), but bumping the pin means verifying signed checksums by hand (`packaging/basic/README.md`, "Update mise") and needs github.com, unreachable from this cloud session. Not part of this issue; one pin file keeps both images moving together when it is bumped.
- Claude Code stays at 2.1.337 (the npm `latest` today). The base image digest and Rust 1.97 are untouched.
- **Rejected**: a second `mise.sha256` for the daemon image (two pins drift); `apt install mise` (not in bookworm).

## R4: One tool list

- **Decision**: third field `session` on `scripts/image-binaries.list`; readers take fields by position and ignore extras (`image-smoke.sh` reads `binary image _`, `image_binaries.rs` the first word), so no reader breaks. The preflight selects `session` rows.
- **Rejected**: a new `scripts/session-tools.list` (spec FR-006 forbids a second file).

## R5: Identity check in the preflight

- **Decision**: `git -c user.useConfigOnly=true var GIT_AUTHOR_IDENT`: honours `GIT_AUTHOR_*`, `user.*` and refuses the auto-detected `user@host`. Exits non-zero with no identity, so no parsing.
- **Rejected**: `git config user.email` (ignores the environment, today's bug); checking the variables by hand (misses `user.name` plus `EMAIL` combinations git accepts).

## R6: Where "no identity" is reported (clarification Q1)

- **Decision**: one `tracing::warn!` naming the project plus the same line in the order's acknowledgement, once per order. The ack text field is confirmed in the first M1 task; if `OperationResult::Ack` carries none, the existing daemon notice message pattern (`env_notice.rs`) is used instead and the plan records it in the task.
