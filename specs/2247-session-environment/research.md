# Research: #2247 session environment

## R1: Identity (moved)

The identity routes research moved to #2248 (D3).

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

## R5: Drift test extraction

- **Decision**: `scripts/tests/session-tool-list.test.sh` checks, for every `scripts/autopilot/*.sh`, each name of a fixed set (`git gh jq python3 mise cargo uptime`) at command position on non-comment lines, i.e. the first word of a line or the word after `|`, `;`, `&&`, `||` or `$(` (`grep -E '(^|[|;]|&&|\|\||\$\()[[:space:]]*<name>([[:space:]]|$)'`); a name a script calls must be a `session` row or on the test's allow-list. The test also reads the names in `preflight.sh`'s `tools=(...)` and `tools+=` lines under the same rule. The allow-list holds `rust-analyzer` (optional: the preflight requires it only with `PREFLIGHT_NEED_LSP=1`, so it is not a `session` row) with its reason on the line. Coreutils and POSIX tools the scripts also call (`awk sed grep tr paste wc sort nproc`, and `timeout` if a script ever calls it) and host-only `sysctl vm_stat` are not in the fixed set, so they are excused by construction; the test header says so. Reverse direction: every `session` row appears in at least one script or in `preflight.sh`'s own set (`git`, `gh`).
- **Why**: the survey (command-position match, as above) found `supervisor.sh` calling `awk sed grep tr paste wc sort nproc sysctl vm_stat` as well, `jq` in 12 scripts, `git` in 19, `gh` in 9, and `python3`, `mise`, `cargo`, `uptime` in one each. A plain word match (`grep -w`) is wrong here: it hits `timeout` in `gate-hook.sh:26,:32` (a jq field `.tool_input.timeout` and an error string) and `shellcheck` in a comment (`supervisor-recover.sh:25`), none of them a call; no script calls `timeout` or `shellcheck` at command position today, so neither is in the set. A list of "every command word" would be noise; a fixed set of tools an image must add is the real drift risk.
- **Rejected**: parsing every command word of every script (false positives, no signal).

## R6: Preflight missing-tool message

- **Decision**: `preflight.sh` takes `session` rows from the list, keeps a hint table (needed-by text and install hint) keyed by tool name, and prints one `  - missing tool <t>: ...` line each. A row without a hint-table entry gets a generic hint, and the drift test fails when one lacks an entry.
